use crate::avif_dec;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage};
use lcms2::{ColorSpaceSignature, Intent, PixelFormat, Profile, Transform};
use std::io::Cursor;

const MAX_IMAGE_DIM: u32 = 32_768;
const MAX_DECODE_ALLOC_BYTES: u64 = 512 * 1024 * 1024;
const MAX_HEIC_PIXELS: usize = 100_000_000;
const MAX_HEIC_ITEM_PAYLOAD_BYTES: usize = 256 * 1024 * 1024;
const MAX_HEIC_PICTURE_MEMORY_BYTES: usize = 512 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct DecodedMetadata {
    pub icc_profile: Option<Vec<u8>>,
    pub decoder_orientation: Option<Orientation>,
}

/// Checks whether raw bytes match an HEIC/HEIF ISOBMFF container header.
pub fn is_heic_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    let brand = &bytes[8..12];
    matches!(
        brand,
        b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1"
    )
}

/// Decodes image pixels along with embedded ICC profile and decoder orientation metadata.
/// Supports HEIC/HEIF (`heif-oxide`) and AVIF (`avif-parse` + `rav1d` + `yuv`) in addition to standard `image` formats,
/// while enforcing strict memory and dimension limits against decompression bombs.
pub fn decode_with_metadata(bytes: &[u8]) -> Result<(DynamicImage, DecodedMetadata), String> {
    if is_heic_bytes(bytes) {
        let mut limits = heif_oxide::Limits::default();
        limits.max_pixels = MAX_HEIC_PIXELS;
        limits.max_item_payload_bytes = MAX_HEIC_ITEM_PAYLOAD_BYTES;
        limits.max_picture_memory_bytes = MAX_HEIC_PICTURE_MEMORY_BYTES;

        let decoded = heif_oxide::decode_bytes_with(bytes, &limits)
            .map_err(|e| format!("Failed to decode HEIC/HEIF image: {e}"))?;
        let w = decoded.width;
        let h = decoded.height;
        let rgba_bytes = decoded.to_rgba8();
        let rgba = RgbaImage::from_raw(w, h, rgba_bytes)
            .ok_or_else(|| "Failed to rebuild RGBA image from HEIC buffer".to_string())?;
        // heif-oxide already applies container orientation and converts Display P3 to sRGB
        return Ok((DynamicImage::ImageRgba8(rgba), DecodedMetadata::default()));
    }

    if avif_dec::is_avif_bytes(bytes) {
        let img = avif_dec::decode_avif_bytes(bytes)?;
        return Ok((img, DecodedMetadata::default()));
    }

    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIM);
    limits.max_image_height = Some(MAX_IMAGE_DIM);
    limits.max_alloc = Some(MAX_DECODE_ALLOC_BYTES);

    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("Failed to inspect image header: {e}"))?;
    reader.limits(limits);

    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("Failed to initialize bounded image decoder: {e}"))?;
    let icc_profile = decoder.icc_profile().ok().flatten();
    let decoder_orientation = decoder.orientation().ok();
    let img = DynamicImage::from_decoder(decoder)
        .map_err(|e| format!("Failed to decode image from decoder: {e}"))?;

    Ok((
        img,
        DecodedMetadata {
            icc_profile,
            decoder_orientation,
        },
    ))
}

fn is_srgb_identity_transform(transform: &Transform<[u8; 3], [u8; 3]>) -> bool {
    const SAMPLES: [u8; 3] = [0, 128, 255];
    let mut probe_in = [[0u8; 3]; 27];
    let mut idx = 0usize;
    for &r in &SAMPLES {
        for &g in &SAMPLES {
            for &b in &SAMPLES {
                probe_in[idx] = [r, g, b];
                idx += 1;
            }
        }
    }
    let mut probe_out = probe_in;
    transform.transform_in_place(&mut probe_out);

    probe_in.iter().zip(probe_out.iter()).all(|(a, b)| {
        a[0].abs_diff(b[0]) <= 1 && a[1].abs_diff(b[1]) <= 1 && a[2].abs_diff(b[2]) <= 1
    })
}

/// Converts an image with an embedded RGB ICC color profile (e.g. Display P3, Adobe RGB, ProPhoto RGB)
/// into standard sRGB using LittleCMS2, preserving the alpha channel untouched.
/// Standard sRGB profiles are detected via a 27-point identity check and short-circuited without modifying pixels.
/// Returns `(image, was_converted)`.
pub fn normalize_to_srgb(img: DynamicImage, icc_profile: Option<&[u8]>) -> (DynamicImage, bool) {
    let Some(icc_bytes) = icc_profile.filter(|b| !b.is_empty()) else {
        return (img, false);
    };

    let Ok(src_profile) = Profile::new_icc(icc_bytes) else {
        return (img, false);
    };

    if src_profile.color_space() != ColorSpaceSignature::RgbData {
        return (img, false);
    }

    let srgb_profile = Profile::new_srgb();
    let Ok(transform) = Transform::<[u8; 3], [u8; 3]>::new(
        &src_profile,
        PixelFormat::RGB_8,
        &srgb_profile,
        PixelFormat::RGB_8,
        Intent::Perceptual,
    ) else {
        return (img, false);
    };

    if is_srgb_identity_transform(&transform) {
        return (img, false);
    }

    let w = img.width();
    let row_len = w as usize;
    let mut row_rgb: Vec<[u8; 3]> = vec![[0, 0, 0]; row_len];

    if img.color().has_alpha() {
        let mut rgba = img.to_rgba8();
        let stride = (w as usize) * 4;
        let raw = rgba.as_mut();
        for row_bytes in raw.chunks_exact_mut(stride) {
            for (dst, src) in row_rgb.iter_mut().zip(row_bytes.as_chunks::<4>().0.iter()) {
                *dst = [src[0], src[1], src[2]];
            }
            transform.transform_in_place(&mut row_rgb);
            for (dst_px, src_px) in row_bytes
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(row_rgb.iter())
            {
                dst_px[0] = src_px[0];
                dst_px[1] = src_px[1];
                dst_px[2] = src_px[2];
            }
        }
        (DynamicImage::ImageRgba8(rgba), true)
    } else {
        let mut rgb = img.to_rgb8();
        let stride = (w as usize) * 3;
        let raw = rgb.as_mut();
        for row_bytes in raw.chunks_exact_mut(stride) {
            for (dst, src) in row_rgb.iter_mut().zip(row_bytes.as_chunks::<3>().0.iter()) {
                *dst = [src[0], src[1], src[2]];
            }
            transform.transform_in_place(&mut row_rgb);
            for (dst_px, src_px) in row_bytes
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .zip(row_rgb.iter())
            {
                dst_px[0] = src_px[0];
                dst_px[1] = src_px[1];
                dst_px[2] = src_px[2];
            }
        }
        (DynamicImage::ImageRgb8(rgb), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbImage;
    use rgb::FromSlice;

    #[test]
    fn srgb_identity_icc_skips_redundant_conversion() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_fn(4, 4, |x, y| {
            image::Rgb([(x * 40) as u8, (y * 50) as u8, 128])
        }));
        let srgb_icc = Profile::new_srgb().icc().expect("srgb icc bytes");
        let (out, converted) = normalize_to_srgb(img.clone(), Some(&srgb_icc));
        assert!(!converted);
        assert_eq!(out.to_rgb8().as_raw(), img.to_rgb8().as_raw());
    }

    #[test]
    fn limits_reject_oversized_png_dimensions() {
        // Minimal crafted PNG header with 40000x40000 IHDR (> MAX_IMAGE_DIM 32768)
        let mut crafted = Vec::new();
        crafted.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        crafted.extend_from_slice(&13u32.to_be_bytes());
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(b"IHDR");
        ihdr.extend_from_slice(&40_000u32.to_be_bytes());
        ihdr.extend_from_slice(&40_000u32.to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        let crc = {
            // Simple IEEE CRC32 for chunk validity
            let mut c = 0xffff_ffffu32;
            for &b in &ihdr {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 {
                        (c >> 1) ^ 0xedb8_8320
                    } else {
                        c >> 1
                    };
                }
            }
            !c
        };
        crafted.extend_from_slice(&ihdr);
        crafted.extend_from_slice(&crc.to_be_bytes());

        let err = decode_with_metadata(&crafted).unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn decode_with_metadata_handles_avif_payload() {
        let mut rgba = Vec::with_capacity(16 * 16 * 4);
        for y in 0..16 {
            for x in 0..16 {
                rgba.extend_from_slice(&[(x * 15) as u8, (y * 15) as u8, 200, 255]);
            }
        }
        let img = ravif::Img::new(rgba.as_rgba(), 16, 16);
        let enc = ravif::Encoder::new()
            .with_quality(80.0)
            .with_speed(8)
            .with_num_threads(Some(1))
            .encode_rgba(img)
            .expect("encode avif");
        let (decoded, _meta) = decode_with_metadata(&enc.avif_file).expect("decode avif via color");
        assert_eq!(decoded.width(), 16);
        assert_eq!(decoded.height(), 16);
    }
}
