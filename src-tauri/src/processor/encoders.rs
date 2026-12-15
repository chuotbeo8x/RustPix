use crate::config::AppConfig;
use crate::processor::transforms::{parse_hex_rgb, to_rgb24_composited};
use crate::processor::{CopyrightMetadata, TargetFormat};
use crate::visual::{self, ImageContentType};
use image::DynamicImage;
use rgb::FromSlice;

/// Encodes an image to progressive JPEG using MozJPEG.
pub(crate) fn encode_jpeg_mozjpeg(
    img: &DynamicImage,
    quality: u8,
    bg_rgb: [u8; 3],
    copyright_meta: Option<&CopyrightMetadata>,
) -> Result<Vec<u8>, String> {
    let (rgb, w, h) = to_rgb24_composited(img, bg_rgb);
    let q = quality.clamp(1, 100) as f32;
    let comment = copyright_meta.and_then(|m| m.combined_comment());

    std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || -> Result<Vec<u8>, String> {
            let mut comp = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
            comp.set_size(w, h);
            comp.set_quality(q);
            comp.set_progressive_mode();
            comp.set_optimize_coding(true);

            let mut comp = comp
                .start_compress(Vec::new())
                .map_err(|e| format!("MozJPEG start_compress error: {e}"))?;
            if let Some(ref text) = comment {
                comp.write_marker(mozjpeg::Marker::COM, text.as_bytes());
            }
            comp.write_scanlines(&rgb)
                .map_err(|e| format!("MozJPEG write_scanlines error: {e}"))?;
            comp.finish()
                .map_err(|e| format!("MozJPEG finish error: {e}"))
        },
    ))
    .unwrap_or_else(|_| Err("MozJPEG panicked while encoding JPEG".to_string()))
}

pub(crate) fn encode_lossless_png_raw_with_meta(
    img: &DynamicImage,
    copyright_meta: Option<&CopyrightMetadata>,
) -> Result<Vec<u8>, String> {
    let w = img.width();
    let h = img.height();
    let mut png_buf = Vec::new();
    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let mut encoder = png::Encoder::new(&mut png_buf, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        if let Some(meta) = copyright_meta {
            if let Some(ref artist) = meta.artist {
                let _ = encoder.add_text_chunk("Author".to_string(), artist.clone());
            }
            if let Some(ref copy) = meta.copyright {
                let _ = encoder.add_text_chunk("Copyright".to_string(), copy.clone());
            }
        }
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG RGBA header error: {e}"))?;
        writer
            .write_image_data(rgba.as_raw())
            .map_err(|e| format!("PNG RGBA write error: {e}"))?;
    } else {
        let rgb = img.to_rgb8();
        let mut encoder = png::Encoder::new(&mut png_buf, w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        if let Some(meta) = copyright_meta {
            if let Some(ref artist) = meta.artist {
                let _ = encoder.add_text_chunk("Author".to_string(), artist.clone());
            }
            if let Some(ref copy) = meta.copyright {
                let _ = encoder.add_text_chunk("Copyright".to_string(), copy.clone());
            }
        }
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG RGB header error: {e}"))?;
        writer
            .write_image_data(rgb.as_raw())
            .map_err(|e| format!("PNG RGB write error: {e}"))?;
    }
    Ok(png_buf)
}

pub(crate) fn encode_lossless_png_raw(img: &DynamicImage) -> Result<Vec<u8>, String> {
    encode_lossless_png_raw_with_meta(img, None)
}

/// Encodes an image to PNG via zero-copy ImageQuant quantization (when quality < 100) + Oxipng lossless optimization.
pub(crate) fn encode_png_quant_oxipng(
    img: &DynamicImage,
    quality: u8,
    preset: u8,
    copyright_meta: Option<&CopyrightMetadata>,
) -> Result<Vec<u8>, String> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let q = quality.clamp(1, 100);
    let has_meta = copyright_meta.is_some_and(|m| !m.is_empty());

    let png_buf = if q < 100 {
        let rgba = img.to_rgba8();
        let mut attr = imagequant::new();
        attr.set_quality(0, q)
            .map_err(|e| format!("ImageQuant set_quality error: {e}"))?;
        attr.set_speed(4)
            .map_err(|e| format!("ImageQuant set_speed error: {e}"))?;

        let mut iq_img = attr
            .new_image_borrowed(rgba.as_raw().as_rgba(), w, h, 0.0)
            .map_err(|e| format!("ImageQuant new_image_borrowed error: {e}"))?;
        let mut res = attr
            .quantize(&mut iq_img)
            .map_err(|e| format!("ImageQuant quantize error: {e}"))?;
        res.set_dithering_level(1.0)
            .map_err(|e| format!("ImageQuant dithering error: {e}"))?;
        let (palette, indices) = res
            .remapped(&mut iq_img)
            .map_err(|e| format!("ImageQuant remapped error: {e}"))?;

        let mut buf = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut buf, w as u32, h as u32);
            encoder.set_color(png::ColorType::Indexed);
            encoder.set_depth(png::BitDepth::Eight);

            let palette_rgb: Vec<u8> = palette.iter().flat_map(|c| [c.r, c.g, c.b]).collect();
            encoder.set_palette(palette_rgb);

            let trns: Vec<u8> = palette.iter().map(|c| c.a).collect();
            let trns_len = trns.iter().rposition(|&a| a < 255).map_or(0, |i| i + 1);
            if trns_len > 0 {
                encoder.set_trns(&trns[..trns_len]);
            }

            if let Some(meta) = copyright_meta {
                if let Some(ref artist) = meta.artist {
                    let _ = encoder.add_text_chunk("Author".to_string(), artist.clone());
                }
                if let Some(ref copy) = meta.copyright {
                    let _ = encoder.add_text_chunk("Copyright".to_string(), copy.clone());
                }
            }

            let mut writer = encoder
                .write_header()
                .map_err(|e| format!("PNG header write error: {e}"))?;
            writer
                .write_image_data(&indices)
                .map_err(|e| format!("PNG image data write error: {e}"))?;
        }
        buf
    } else {
        encode_lossless_png_raw_with_meta(img, copyright_meta)?
    };

    let mut oxi_opts = oxipng::Options::from_preset(preset.clamp(0, 6));
    oxi_opts.strip = if has_meta {
        oxipng::StripChunks::None
    } else {
        oxipng::StripChunks::Safe
    };
    oxipng::optimize_from_memory(&png_buf, &oxi_opts).map_err(|e| format!("Oxipng error: {e}"))
}

/// Encodes an image to AVIF using pure-Rust `ravif` with zero-copy pixel slice conversion.
/// When `in_batch` is true, rav1e runs single-threaded per file so Rayon worker pools never oversubscribe CPU/RAM.
pub(crate) fn encode_avif(
    img: &DynamicImage,
    quality: u8,
    in_batch: bool,
) -> Result<Vec<u8>, String> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let q = quality.clamp(1, 100) as f32;
    let threads = if in_batch { Some(1) } else { None };

    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let res = ravif::Encoder::new()
            .with_quality(q)
            .with_alpha_quality(q)
            .with_speed(6)
            .with_num_threads(threads)
            .encode_rgba(ravif::Img::new(rgba.as_raw().as_rgba(), w, h))
            .map_err(|e| format!("AVIF RGBA encode error: {e}"))?;
        Ok(res.avif_file)
    } else {
        let rgb = img.to_rgb8();
        let res = ravif::Encoder::new()
            .with_quality(q)
            .with_speed(6)
            .with_num_threads(threads)
            .encode_rgb(ravif::Img::new(rgb.as_raw().as_rgb(), w, h))
            .map_err(|e| format!("AVIF RGB encode error: {e}"))?;
        Ok(res.avif_file)
    }
}

/// Encodes an image to WebP using libwebp (`webp` crate).
pub(crate) fn encode_webp(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let w = img.width();
    let h = img.height();
    let q = quality.clamp(1, 100);

    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let encoder = webp::Encoder::from_rgba(rgba.as_raw(), w, h);
        let mem = if q >= 100 {
            encoder.encode_lossless()
        } else {
            encoder.encode(q as f32)
        };
        Ok(mem.to_vec())
    } else {
        let rgb = img.to_rgb8();
        let encoder = webp::Encoder::from_rgb(rgb.as_raw(), w, h);
        let mem = if q >= 100 {
            encoder.encode_lossless()
        } else {
            encoder.encode(q as f32)
        };
        Ok(mem.to_vec())
    }
}

pub(crate) fn encode_target(
    img: &DynamicImage,
    target_fmt: TargetFormat,
    quality: u8,
    png_preset: u8,
    bg_rgb: [u8; 3],
    copyright_meta: Option<&CopyrightMetadata>,
    in_batch: bool,
) -> Result<Vec<u8>, String> {
    match target_fmt {
        TargetFormat::Jpeg => encode_jpeg_mozjpeg(img, quality, bg_rgb, copyright_meta),
        TargetFormat::Png => encode_png_quant_oxipng(img, quality, png_preset, copyright_meta),
        TargetFormat::Webp => encode_webp(img, quality),
        TargetFormat::Avif => encode_avif(img, quality, in_batch),
        TargetFormat::Gif | TargetFormat::Svg => Err(
            "Internal encode_target does not handle vector or animated GIF directly".to_string(),
        ),
    }
}

/// Binary searches quality `[10..=95]` to find the highest quality whose output stays `<= target_bytes`.
/// Returns `(bytes, chosen_quality, target_kb_unmet)`.
#[allow(clippy::too_many_arguments)]
fn encode_to_target_size(
    img: &DynamicImage,
    target_fmt: TargetFormat,
    target_bytes: usize,
    png_preset: u8,
    bg_rgb: [u8; 3],
    copyright_meta: Option<&CopyrightMetadata>,
    in_batch: bool,
) -> Result<(Vec<u8>, u8, bool), String> {
    let mut lo: u8 = 10;
    let mut hi: u8 = 95;
    let mut best_fit: Option<(Vec<u8>, u8)> = None;
    let mut smallest_fallback: Option<(Vec<u8>, u8)> = None;

    for _ in 0..7 {
        if lo > hi {
            break;
        }
        let mid = lo + (hi - lo) / 2;
        let bytes = encode_target(
            img,
            target_fmt,
            mid,
            png_preset,
            bg_rgb,
            copyright_meta,
            in_batch,
        )?;

        let replace_smallest = smallest_fallback
            .as_ref()
            .is_none_or(|(b, _)| bytes.len() < b.len());
        if replace_smallest {
            smallest_fallback = Some((bytes.clone(), mid));
        }

        if bytes.len() <= target_bytes {
            best_fit = Some((bytes, mid));
            if mid == hi {
                break;
            }
            lo = mid + 1;
        } else {
            if mid == lo {
                break;
            }
            hi = mid - 1;
        }
    }

    if let Some((bytes, q)) = best_fit {
        Ok((bytes, q, false))
    } else if let Some((bytes, q)) = smallest_fallback {
        let unmet = bytes.len() > target_bytes;
        Ok((bytes, q, unmet))
    } else {
        Err("Target size search did not produce encoded bytes".to_string())
    }
}

pub(crate) fn encode_with_strategy(
    img: &DynamicImage,
    target_fmt: TargetFormat,
    options: &AppConfig,
    content_type: ImageContentType,
    copyright_meta: Option<&CopyrightMetadata>,
    in_batch: bool,
) -> Result<(Vec<u8>, u8, Option<f64>, bool), String> {
    let bg_rgb = parse_hex_rgb(&options.jpeg_bg_color);

    if let Some(target_kb) = options.target_size_kb.filter(|&k| k > 0) {
        let target_bytes = (target_kb as usize).saturating_mul(1024);
        let (bytes, q, unmet) = encode_to_target_size(
            img,
            target_fmt,
            target_bytes,
            options.png_preset,
            bg_rgb,
            copyright_meta,
            in_batch,
        )?;
        return Ok((bytes, q, None, unmet));
    }

    if options.dssim_enabled && target_fmt != TargetFormat::Avif {
        let effective_target = match content_type {
            ImageContentType::Graphic => (options.dssim_target * 0.75).max(0.0005),
            ImageContentType::Photo => options.dssim_target,
        };
        let flattened_ref;
        let dssim_ref = if target_fmt == TargetFormat::Jpeg && img.color().has_alpha() {
            flattened_ref = visual::composite_alpha_on_bg(img, bg_rgb);
            &flattened_ref
        } else {
            img
        };
        let search =
            visual::find_optimal_quality_dssim(dssim_ref, effective_target, 40, 95, |q| {
                encode_target(
                    img,
                    target_fmt,
                    q,
                    options.png_preset,
                    bg_rgb,
                    copyright_meta,
                    in_batch,
                )
            })?;
        Ok((
            search.bytes,
            search.chosen_quality,
            Some(search.measured_dssim),
            false,
        ))
    } else {
        let bytes = encode_target(
            img,
            target_fmt,
            options.quality,
            options.png_preset,
            bg_rgb,
            copyright_meta,
            in_batch,
        )?;
        Ok((bytes, options.quality, None, false))
    }
}
