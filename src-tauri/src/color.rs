use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage, RgbaImage};
use lcms2::{ColorSpaceSignature, Intent, PixelFormat, Profile, Transform};
use std::io::Cursor;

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
/// Supports HEIC/HEIF via pure-Rust `heif-oxide` in addition to standard `image` formats.
pub fn decode_with_metadata(bytes: &[u8]) -> Result<(DynamicImage, DecodedMetadata), String> {
    if is_heic_bytes(bytes) {
        let decoded = heif_oxide::decode_bytes(bytes)
            .map_err(|e| format!("Failed to decode HEIC/HEIF image: {e}"))?;
        let w = decoded.width as u32;
        let h = decoded.height as u32;
        let rgba_bytes = decoded.to_rgba8();
        let rgba = RgbaImage::from_raw(w, h, rgba_bytes)
            .ok_or_else(|| "Failed to rebuild RGBA image from HEIC buffer".to_string())?;
        // heif-oxide already applies container orientation and converts Display P3 to sRGB
        return Ok((DynamicImage::ImageRgba8(rgba), DecodedMetadata::default()));
    }

    if let Ok(reader) = ImageReader::new(Cursor::new(bytes)).with_guessed_format() {
        if let Ok(mut decoder) = reader.into_decoder() {
            let icc_profile = decoder.icc_profile().ok().flatten();
            let decoder_orientation = decoder.orientation().ok();
            let img = DynamicImage::from_decoder(decoder)
                .map_err(|e| format!("Failed to decode image from decoder: {e}"))?;
            return Ok((
                img,
                DecodedMetadata {
                    icc_profile,
                    decoder_orientation,
                },
            ));
        }
    }

    let img =
        image::load_from_memory(bytes).map_err(|e| format!("Failed to decode image: {e}"))?;
    Ok((img, DecodedMetadata::default()))
}

/// Converts an image with an embedded RGB ICC color profile (e.g. Display P3, Adobe RGB, ProPhoto RGB)
/// into standard sRGB using LittleCMS2, preserving the alpha channel untouched.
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

    let w = img.width();
    let h = img.height();

    if img.color().has_alpha() {
        let mut rgba = img.to_rgba8();
        let mut rgb_pixels: Vec<[u8; 3]> =
            rgba.pixels().map(|p| [p[0], p[1], p[2]]).collect();
        transform.transform_in_place(&mut rgb_pixels);

        for (dst, src) in rgba.pixels_mut().zip(rgb_pixels.iter()) {
            dst[0] = src[0];
            dst[1] = src[1];
            dst[2] = src[2];
        }

        (DynamicImage::ImageRgba8(rgba), true)
    } else {
        let rgb = img.to_rgb8();
        let mut rgb_pixels: Vec<[u8; 3]> =
            rgb.pixels().map(|p| [p[0], p[1], p[2]]).collect();
        transform.transform_in_place(&mut rgb_pixels);

        let mut flat = Vec::with_capacity(rgb_pixels.len() * 3);
        for px in rgb_pixels {
            flat.extend_from_slice(&px);
        }

        let Some(rebuilt) = RgbImage::from_raw(w, h, flat) else {
            return (DynamicImage::ImageRgb8(rgb), false);
        };
        (DynamicImage::ImageRgb8(rebuilt), true)
    }
}
