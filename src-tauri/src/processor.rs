use crate::color;
use crate::config::{AppConfig, OutputFormat};
use crate::gif_opt;
use crate::svg_opt;
use crate::visual::{self, ImageContentType};
use crate::watermark;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use exif::{In, Reader as ExifReader, Tag};
use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::metadata::Orientation;
use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Instant;
use walkdir::WalkDir;

pub const OUTPUT_SUBDIR: &str = "rustpix_output";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetectedFormat {
    Jpeg,
    Png,
    Webp,
    Avif,
    Gif,
    Svg,
    Other,
}

impl DetectedFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::Webp => "WebP",
            Self::Avif => "AVIF",
            Self::Gif => "GIF",
            Self::Svg => "SVG",
            Self::Other => "OTHER",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetFormat {
    Jpeg,
    Png,
    Webp,
    Avif,
    Gif,
    Svg,
}

impl TargetFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Avif => "avif",
            Self::Gif => "gif",
            Self::Svg => "svg",
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::Webp => "WebP",
            Self::Avif => "AVIF",
            Self::Gif => "GIF",
            Self::Svg => "SVG",
        }
    }

    fn mime_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Avif => "image/avif",
            Self::Gif => "image/gif",
            Self::Svg => "image/svg+xml",
        }
    }
}

#[derive(Debug, Clone, Default)]
struct CopyrightMetadata {
    artist: Option<String>,
    copyright: Option<String>,
}

impl CopyrightMetadata {
    fn is_empty(&self) -> bool {
        self.artist.is_none() && self.copyright.is_none()
    }

    fn combined_comment(&self) -> Option<String> {
        match (&self.copyright, &self.artist) {
            (Some(c), Some(a)) => Some(format!("Copyright: {c} | Author: {a}")),
            (Some(c), None) => Some(format!("Copyright: {c}")),
            (None, Some(a)) => Some(format!("Author: {a}")),
            (None, None) => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InMemoryOptimizeResult {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub extension: String,
    pub original_size: u64,
    pub new_size: u64,
    pub saved_percent: f64,
    pub original_format: String,
    pub output_format: String,
    pub content_type: String,
    pub used_quality: u8,
    pub measured_dssim: Option<f64>,
    pub kept_original: bool,
    pub resized: bool,
    pub exif_rotated: bool,
    pub srgb_converted: bool,
    pub watermark_applied: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SrcsetVariant {
    pub width: u32,
    pub height: u32,
    pub file_name: String,
    pub output_path: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComparisonPreview {
    pub before_data_url: String,
    pub after_data_url: String,
    pub before_width: u32,
    pub before_height: u32,
    pub after_width: u32,
    pub after_height: u32,
}

/// Result returned and emitted per processed file.
#[derive(Debug, Clone, Serialize)]
pub struct FileProcessResult {
    pub file_name: String,
    pub input_path: String,
    pub output_path: String,
    pub original_size: u64,
    pub new_size: u64,
    pub saved_bytes: i64,
    pub saved_percent: f64,
    pub original_format: String,
    pub output_format: String,
    pub kept_original: bool,
    pub resized: bool,
    pub exif_rotated: bool,
    pub srgb_converted: bool,
    pub content_type: String,
    pub used_quality: u8,
    pub measured_dssim: Option<f64>,
    pub watermark_applied: bool,
    pub srcset_variants: Vec<SrcsetVariant>,
    pub srcset_attr: Option<String>,
    pub status: String,
    pub error: Option<String>,
    pub duration_ms: u128,
}

/// Checks whether a file path has a supported image extension.
pub fn is_supported_image(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "avif" | "bmp" | "tif" | "tiff" | "gif" | "svg"
    )
}

/// Expands input file and directory paths recursively into a deduplicated list of image files.
/// Skips `rustpix_output` directories to avoid re-processing already optimized outputs.
pub fn collect_image_files(input_paths: &[String]) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();

    for raw in input_paths {
        let path = PathBuf::from(raw);
        if path.is_file() {
            if is_supported_image(&path) && seen.insert(path.clone()) {
                files.push(path);
            }
        } else if path.is_dir() {
            let walker = WalkDir::new(&path)
                .follow_links(false)
                .into_iter()
                .filter_entry(|entry| {
                    if entry.file_type().is_dir() {
                        entry.file_name().to_string_lossy() != OUTPUT_SUBDIR
                    } else {
                        true
                    }
                });

            for entry in walker.flatten() {
                let p = entry.path();
                if entry.file_type().is_file() && is_supported_image(p) {
                    let owned = p.to_path_buf();
                    if seen.insert(owned.clone()) {
                        files.push(owned);
                    }
                }
            }
        }
    }

    files
}

/// Reads the primary EXIF Orientation tag (1..=8) from raw image bytes.
fn read_exif_orientation(bytes: &[u8]) -> Option<u32> {
    let mut cursor = Cursor::new(bytes);
    let exif = ExifReader::new().read_from_container(&mut cursor).ok()?;
    let field = exif.get_field(Tag::Orientation, In::PRIMARY)?;
    field.value.get_uint(0)
}

fn read_copyright_metadata(bytes: &[u8]) -> CopyrightMetadata {
    let mut cursor = Cursor::new(bytes);
    let Ok(exif) = ExifReader::new().read_from_container(&mut cursor) else {
        return CopyrightMetadata::default();
    };
    let clean_field = |tag: Tag| -> Option<String> {
        let field = exif.get_field(tag, In::PRIMARY)?;
        let raw = field.display_value().to_string();
        let trimmed = raw.trim().trim_matches('"').trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    };
    CopyrightMetadata {
        artist: clean_field(Tag::Artist),
        copyright: clean_field(Tag::Copyright),
    }
}

/// Rotates/flips decoded pixels according to EXIF Orientation or decoder metadata.
fn apply_exif_and_decoder_orientation(
    mut img: DynamicImage,
    exif_orientation: Option<u32>,
    decoder_orientation: Option<Orientation>,
) -> (DynamicImage, bool) {
    if let Some(ori @ 2..=8) = exif_orientation {
        let rotated = match ori {
            2 => img.fliph(),
            3 => img.rotate180(),
            4 => img.flipv(),
            5 => img.rotate90().fliph(),
            6 => img.rotate90(),
            7 => img.rotate270().fliph(),
            8 => img.rotate270(),
            _ => img,
        };
        return (rotated, true);
    }

    if exif_orientation.is_none() {
        if let Some(ori) = decoder_orientation {
            if ori != Orientation::NoTransforms {
                img.apply_orientation(ori);
                return (img, true);
            }
        }
    }

    (img, false)
}

/// Resizes an image proportionally to `target_w` using SIMD Lanczos3.
pub fn resize_to_width(img: &DynamicImage, target_w: u32) -> Result<DynamicImage, String> {
    let src_w = img.width();
    let src_h = img.height();
    if target_w == 0 || src_w == 0 || src_h == 0 || src_w <= target_w {
        return Ok(img.clone());
    }

    let target_h = ((src_h as f64) * (target_w as f64 / src_w as f64))
        .round()
        .max(1.0) as u32;

    let mut resizer = Resizer::new();

    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let src_fir = FirImage::from_vec_u8(src_w, src_h, rgba.into_raw(), PixelType::U8x4)
            .map_err(|e| format!("Failed to prepare RGBA resize buffer: {e}"))?;
        let mut dst_fir = FirImage::new(target_w, target_h, PixelType::U8x4);
        let opts = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3))
            .use_alpha(true);
        resizer
            .resize(&src_fir, &mut dst_fir, Some(&opts))
            .map_err(|e| format!("RGBA resize failed: {e}"))?;
        let out_img = RgbaImage::from_raw(target_w, target_h, dst_fir.into_vec())
            .ok_or_else(|| "Failed to rebuild resized RGBA image".to_string())?;
        Ok(DynamicImage::ImageRgba8(out_img))
    } else {
        let rgb = img.to_rgb8();
        let src_fir = FirImage::from_vec_u8(src_w, src_h, rgb.into_raw(), PixelType::U8x3)
            .map_err(|e| format!("Failed to prepare RGB resize buffer: {e}"))?;
        let mut dst_fir = FirImage::new(target_w, target_h, PixelType::U8x3);
        let opts = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3))
            .use_alpha(false);
        resizer
            .resize(&src_fir, &mut dst_fir, Some(&opts))
            .map_err(|e| format!("RGB resize failed: {e}"))?;
        let out_img = RgbImage::from_raw(target_w, target_h, dst_fir.into_vec())
            .ok_or_else(|| "Failed to rebuild resized RGB image".to_string())?;
        Ok(DynamicImage::ImageRgb8(out_img))
    }
}

/// High-speed Lanczos3 SIMD resize down to `max_width` when the image exceeds it.
fn resize_if_needed(img: DynamicImage, max_width: Option<u32>) -> Result<(DynamicImage, bool), String> {
    let Some(target_w) = max_width.filter(|&w| w > 0) else {
        return Ok((img, false));
    };

    if img.width() <= target_w {
        return Ok((img, false));
    }

    let resized = resize_to_width(&img, target_w)?;
    Ok((resized, true))
}

/// Converts an image into tightly packed RGB24 bytes, compositing alpha over white if present.
fn to_rgb24_composited_white(img: &DynamicImage) -> (Vec<u8>, usize, usize) {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if !img.color().has_alpha() {
        return (img.to_rgb8().into_raw(), w, h);
    }

    let rgba = img.to_rgba8();
    let mut rgb = Vec::with_capacity(w * h * 3);
    for px in rgba.pixels() {
        let a = px[3] as u16;
        let inv = 255 - a;
        let r = ((px[0] as u16 * a + 255 * inv) / 255) as u8;
        let g = ((px[1] as u16 * a + 255 * inv) / 255) as u8;
        let b = ((px[2] as u16 * a + 255 * inv) / 255) as u8;
        rgb.push(r);
        rgb.push(g);
        rgb.push(b);
    }
    (rgb, w, h)
}

/// Encodes an image to progressive JPEG using MozJPEG.
fn encode_jpeg_mozjpeg(
    img: &DynamicImage,
    quality: u8,
    copyright_meta: Option<&CopyrightMetadata>,
) -> Result<Vec<u8>, String> {
    let (rgb, w, h) = to_rgb24_composited_white(img);
    let q = quality.clamp(1, 100) as f32;
    let comment = copyright_meta.and_then(|m| m.combined_comment());

    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<Vec<u8>, String> {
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
    }))
    .unwrap_or_else(|_| Err("MozJPEG panicked while encoding JPEG".to_string()))
}

fn encode_lossless_png_raw_with_meta(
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

fn encode_lossless_png_raw(img: &DynamicImage) -> Result<Vec<u8>, String> {
    encode_lossless_png_raw_with_meta(img, None)
}

/// Encodes an image to PNG via ImageQuant palette quantization (when quality < 100) + Oxipng lossless optimization.
fn encode_png_quant_oxipng(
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
        let iq_pixels: Vec<imagequant::RGBA> = rgba
            .pixels()
            .map(|p| imagequant::RGBA::new(p[0], p[1], p[2], p[3]))
            .collect();

        let mut attr = imagequant::new();
        attr.set_quality(0, q)
            .map_err(|e| format!("ImageQuant set_quality error: {e}"))?;
        attr.set_speed(4)
            .map_err(|e| format!("ImageQuant set_speed error: {e}"))?;

        let mut iq_img = attr
            .new_image(iq_pixels, w, h, 0.0)
            .map_err(|e| format!("ImageQuant new_image error: {e}"))?;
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
    oxipng::optimize_from_memory(&png_buf, &oxi_opts)
        .map_err(|e| format!("Oxipng error: {e}"))
}

/// Encodes an image to AVIF using pure-Rust `ravif`.
fn encode_avif(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let q = quality.clamp(1, 100) as f32;

    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let pixels: Vec<ravif::RGBA8> = rgba
            .pixels()
            .map(|p| ravif::RGBA8::new(p[0], p[1], p[2], p[3]))
            .collect();
        let res = ravif::Encoder::new()
            .with_quality(q)
            .with_alpha_quality(q)
            .with_speed(6)
            .encode_rgba(ravif::Img::new(pixels.as_slice(), w, h))
            .map_err(|e| format!("AVIF RGBA encode error: {e}"))?;
        Ok(res.avif_file)
    } else {
        let rgb = img.to_rgb8();
        let pixels: Vec<ravif::RGB8> = rgb
            .pixels()
            .map(|p| ravif::RGB8::new(p[0], p[1], p[2]))
            .collect();
        let res = ravif::Encoder::new()
            .with_quality(q)
            .with_speed(6)
            .encode_rgb(ravif::Img::new(pixels.as_slice(), w, h))
            .map_err(|e| format!("AVIF RGB encode error: {e}"))?;
        Ok(res.avif_file)
    }
}

/// Encodes an image to WebP using libwebp (`webp` crate).
fn encode_webp(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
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

fn encode_target(
    img: &DynamicImage,
    target_fmt: TargetFormat,
    quality: u8,
    png_preset: u8,
    copyright_meta: Option<&CopyrightMetadata>,
) -> Result<Vec<u8>, String> {
    match target_fmt {
        TargetFormat::Jpeg => encode_jpeg_mozjpeg(img, quality, copyright_meta),
        TargetFormat::Png => encode_png_quant_oxipng(img, quality, png_preset, copyright_meta),
        TargetFormat::Webp => encode_webp(img, quality),
        TargetFormat::Avif => encode_avif(img, quality),
        TargetFormat::Gif | TargetFormat::Svg => {
            Err("Internal encode_target does not handle vector or animated GIF directly".to_string())
        }
    }
}

fn encode_with_strategy(
    img: &DynamicImage,
    target_fmt: TargetFormat,
    options: &AppConfig,
    content_type: ImageContentType,
    copyright_meta: Option<&CopyrightMetadata>,
) -> Result<(Vec<u8>, u8, Option<f64>), String> {
    if options.dssim_enabled && target_fmt != TargetFormat::Avif {
        let effective_target = match content_type {
            ImageContentType::Graphic => (options.dssim_target * 0.75).max(0.0005),
            ImageContentType::Photo => options.dssim_target,
        };
        let search = visual::find_optimal_quality_dssim(img, effective_target, 40, 95, |q| {
            encode_target(img, target_fmt, q, options.png_preset, copyright_meta)
        })?;
        Ok((search.bytes, search.chosen_quality, Some(search.measured_dssim)))
    } else {
        let bytes = encode_target(
            img,
            target_fmt,
            options.quality,
            options.png_preset,
            copyright_meta,
        )?;
        Ok((bytes, options.quality, None))
    }
}

fn is_avif_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && (&bytes[8..12] == b"avif" || &bytes[8..12] == b"avis")
}

fn detect_source_format(bytes: &[u8], path: Option<&Path>) -> DetectedFormat {
    if svg_opt::is_svg(bytes, path) {
        return DetectedFormat::Svg;
    }

    if is_avif_bytes(bytes) {
        return DetectedFormat::Avif;
    }

    if let Ok(fmt) = image::guess_format(bytes) {
        return match fmt {
            ImageFormat::Jpeg => DetectedFormat::Jpeg,
            ImageFormat::Png => DetectedFormat::Png,
            ImageFormat::WebP => DetectedFormat::Webp,
            ImageFormat::Gif => DetectedFormat::Gif,
            _ => DetectedFormat::Other,
        };
    }

    match path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => DetectedFormat::Jpeg,
        Some("png") => DetectedFormat::Png,
        Some("webp") => DetectedFormat::Webp,
        Some("avif") => DetectedFormat::Avif,
        Some("gif") => DetectedFormat::Gif,
        Some("svg") => DetectedFormat::Svg,
        _ => DetectedFormat::Other,
    }
}

fn resolve_target_format(
    requested: OutputFormat,
    source: DetectedFormat,
    has_alpha: bool,
    content_type: ImageContentType,
) -> TargetFormat {
    match requested {
        OutputFormat::Jpeg => TargetFormat::Jpeg,
        OutputFormat::Png => TargetFormat::Png,
        OutputFormat::Webp => TargetFormat::Webp,
        OutputFormat::Avif => TargetFormat::Avif,
        OutputFormat::Auto => match source {
            DetectedFormat::Gif => TargetFormat::Gif,
            DetectedFormat::Svg => TargetFormat::Svg,
            _ => match content_type {
                ImageContentType::Graphic => TargetFormat::Png,
                ImageContentType::Photo => TargetFormat::Jpeg,
            },
        },
        OutputFormat::Original => match source {
            DetectedFormat::Jpeg => TargetFormat::Jpeg,
            DetectedFormat::Png => TargetFormat::Png,
            DetectedFormat::Webp => TargetFormat::Webp,
            DetectedFormat::Avif => TargetFormat::Avif,
            DetectedFormat::Gif => TargetFormat::Gif,
            DetectedFormat::Svg => TargetFormat::Svg,
            DetectedFormat::Other => {
                if has_alpha {
                    TargetFormat::Png
                } else {
                    TargetFormat::Jpeg
                }
            }
        },
    }
}

/// Optimizes raw image bytes (SVG, Animated GIF, or raster images) completely in memory.
/// Used directly by the Local HTTP API (`POST /optimize`).
pub fn optimize_bytes_in_memory(
    original_bytes: &[u8],
    path_hint: Option<&Path>,
    options: &AppConfig,
) -> Result<InMemoryOptimizeResult, String> {
    let clean_opts = options.sanitized();
    let original_size = original_bytes.len() as u64;
    let source_fmt = detect_source_format(original_bytes, path_hint);

    // 1. Vector SVG cleanup
    if source_fmt == DetectedFormat::Svg {
        let cleaned = svg_opt::optimize_svg(
            original_bytes,
            clean_opts.quality,
            clean_opts.preserve_copyright,
        )?;
        let kept_original = cleaned.len() as u64 >= original_size;
        let out_bytes = if kept_original {
            original_bytes.to_vec()
        } else {
            cleaned
        };
        let new_size = out_bytes.len() as u64;
        let saved_percent = if original_size > 0 {
            ((original_size as i64 - new_size as i64) as f64 / original_size as f64) * 100.0
        } else {
            0.0
        };
        return Ok(InMemoryOptimizeResult {
            bytes: out_bytes,
            mime_type: TargetFormat::Svg.mime_type().to_string(),
            extension: TargetFormat::Svg.extension().to_string(),
            original_size,
            new_size,
            saved_percent,
            original_format: "SVG".to_string(),
            output_format: "SVG".to_string(),
            content_type: "svg".to_string(),
            used_quality: clean_opts.quality,
            measured_dssim: None,
            kept_original,
            resized: false,
            exif_rotated: false,
            srgb_converted: false,
            watermark_applied: false,
        });
    }

    // 2. Animated GIF (or GIF targeting Original/Auto)
    let is_gif_pipeline = source_fmt == DetectedFormat::Gif
        && (gif_opt::is_animated_gif(original_bytes)
            || matches!(
                clean_opts.output_format,
                OutputFormat::Original | OutputFormat::Auto
            ));
    if is_gif_pipeline {
        let (encoded, did_resize, watermark_applied) =
            gif_opt::optimize_animated_gif(original_bytes, &clean_opts)?;
        let has_transform = did_resize || watermark_applied;
        let kept_original = !has_transform && encoded.len() as u64 >= original_size;
        let out_bytes = if kept_original {
            original_bytes.to_vec()
        } else {
            encoded
        };
        let new_size = out_bytes.len() as u64;
        let saved_percent = if original_size > 0 {
            ((original_size as i64 - new_size as i64) as f64 / original_size as f64) * 100.0
        } else {
            0.0
        };
        return Ok(InMemoryOptimizeResult {
            bytes: out_bytes,
            mime_type: TargetFormat::Gif.mime_type().to_string(),
            extension: TargetFormat::Gif.extension().to_string(),
            original_size,
            new_size,
            saved_percent,
            original_format: "GIF".to_string(),
            output_format: "GIF".to_string(),
            content_type: "gif".to_string(),
            used_quality: clean_opts.quality,
            measured_dssim: None,
            kept_original,
            resized: did_resize,
            exif_rotated: false,
            srgb_converted: false,
            watermark_applied,
        });
    }

    // 3. Raster pipeline
    let exif_ori = read_exif_orientation(original_bytes);
    let copyright_meta = if clean_opts.preserve_copyright {
        Some(read_copyright_metadata(original_bytes))
    } else {
        None
    };
    let copyright_ref = copyright_meta.as_ref().filter(|m| !m.is_empty());
    let (decoded, meta) = color::decode_with_metadata(original_bytes)?;
    let (oriented, exif_rotated) =
        apply_exif_and_decoder_orientation(decoded, exif_ori, meta.decoder_orientation);

    let (color_normalized, srgb_converted) = if clean_opts.normalize_srgb {
        color::normalize_to_srgb(oriented, meta.icc_profile.as_deref())
    } else {
        (oriented, false)
    };

    let analysis = visual::classify_image_content(&color_normalized);
    let target_fmt = resolve_target_format(
        clean_opts.output_format,
        source_fmt,
        color_normalized.color().has_alpha(),
        analysis.content_type,
    );

    let (master_img, did_resize) = resize_if_needed(color_normalized, clean_opts.max_width)?;
    let (watermarked_main, watermark_applied) =
        watermark::apply_watermark(master_img, &clean_opts.watermark)?;

    let (encoded_bytes, used_quality, measured_dssim) = encode_with_strategy(
        &watermarked_main,
        target_fmt,
        &clean_opts,
        analysis.content_type,
        copyright_ref,
    )?;

    let same_format = matches!(
        (source_fmt, target_fmt),
        (DetectedFormat::Jpeg, TargetFormat::Jpeg)
            | (DetectedFormat::Png, TargetFormat::Png)
            | (DetectedFormat::Webp, TargetFormat::Webp)
            | (DetectedFormat::Avif, TargetFormat::Avif)
    );
    let has_visual_transform = did_resize || watermark_applied || exif_rotated || srgb_converted;
    let kept_original =
        same_format && !has_visual_transform && (encoded_bytes.len() as u64) >= original_size;

    let out_bytes = if kept_original {
        original_bytes.to_vec()
    } else {
        encoded_bytes
    };
    let new_size = out_bytes.len() as u64;
    let saved_percent = if original_size > 0 {
        ((original_size as i64 - new_size as i64) as f64 / original_size as f64) * 100.0
    } else {
        0.0
    };

    Ok(InMemoryOptimizeResult {
        bytes: out_bytes,
        mime_type: target_fmt.mime_type().to_string(),
        extension: target_fmt.extension().to_string(),
        original_size,
        new_size,
        saved_percent,
        original_format: source_fmt.as_str().to_string(),
        output_format: target_fmt.as_str().to_string(),
        content_type: analysis.content_type.as_str().to_string(),
        used_quality,
        measured_dssim,
        kept_original,
        resized: did_resize,
        exif_rotated,
        srgb_converted,
        watermark_applied,
    })
}

fn resolve_output_dir(
    input_path: &Path,
    overwrite_original: bool,
    custom_output_dir: Option<&str>,
) -> Result<PathBuf, String> {
    let parent = input_path
        .parent()
        .ok_or_else(|| format!("Invalid file path (no parent): {}", input_path.display()))?;

    if overwrite_original {
        Ok(parent.to_path_buf())
    } else if let Some(custom) = custom_output_dir.map(str::trim).filter(|s| !s.is_empty()) {
        let dir = PathBuf::from(custom);
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create output directory {}: {e}", dir.display()))?;
        Ok(dir)
    } else {
        let dir = parent.join(OUTPUT_SUBDIR);
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create output directory {}: {e}", dir.display()))?;
        Ok(dir)
    }
}

/// Runs the complete Milestone 2 image optimization pipeline:
/// 1. Read original bytes + decode with metadata (ICC profile + decoder orientation)
/// 2. Apply EXIF orientation rotation
/// 3. Normalize ICC color space to sRGB via `lcms2`
/// 4. Auto-classify Photo vs Graphic
/// 5. Resize via SIMD `fast_image_resize` if wider than `max_width`
/// 6. Apply Watermark (text / logo image) if enabled
/// 7. Encode using DSSIM binary search or manual quality (MozJPEG / ImageQuant+Oxipng / WebP)
/// 8. Keep original if same format + no visual transforms + compressed >= original
/// 9. Export responsive `srcset` width variants if enabled
pub fn process_single_image(input_path: &Path, options: &AppConfig) -> FileProcessResult {
    let started = Instant::now();
    let file_name = input_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();
    let input_str = input_path.to_string_lossy().to_string();

    let run = || -> Result<FileProcessResult, String> {
        let clean_opts = options.sanitized();
        let original_bytes =
            fs::read(input_path).map_err(|e| format!("Failed to read file: {e}"))?;
        let original_size = original_bytes.len() as u64;
        let source_fmt = detect_source_format(&original_bytes, Some(input_path));
        let out_dir = resolve_output_dir(
            input_path,
            clean_opts.overwrite_original,
            clean_opts.output_dir.as_deref(),
        )?;
        let stem = input_path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("Invalid file stem: {}", input_path.display()))?;

        // Fast-path SVG & Animated GIF using optimize_bytes_in_memory
        let handle_non_raster = source_fmt == DetectedFormat::Svg
            || (source_fmt == DetectedFormat::Gif
                && (gif_opt::is_animated_gif(&original_bytes)
                    || matches!(
                        clean_opts.output_format,
                        OutputFormat::Original | OutputFormat::Auto
                    )));

        if handle_non_raster {
            let mem_res =
                optimize_bytes_in_memory(&original_bytes, Some(input_path), &clean_opts)?;
            let (out_path_buf, status) = if mem_res.kept_original {
                let out_path = if clean_opts.overwrite_original {
                    input_path.to_path_buf()
                } else {
                    let dst = out_dir.join(&file_name);
                    fs::write(&dst, &original_bytes).map_err(|e| {
                        format!("Failed to copy original image to output folder: {e}")
                    })?;
                    dst
                };
                (out_path, "kept_original".to_string())
            } else {
                let target_name = format!("{stem}.{}", mem_res.extension);
                let out_path = out_dir.join(&target_name);
                fs::write(&out_path, &mem_res.bytes)
                    .map_err(|e| format!("Failed to write optimized image: {e}"))?;
                (out_path, "ok".to_string())
            };

            let saved_bytes = mem_res.original_size as i64 - mem_res.new_size as i64;
            return Ok(FileProcessResult {
                file_name: file_name.clone(),
                input_path: input_str.clone(),
                output_path: out_path_buf.to_string_lossy().to_string(),
                original_size: mem_res.original_size,
                new_size: mem_res.new_size,
                saved_bytes,
                saved_percent: mem_res.saved_percent,
                original_format: mem_res.original_format,
                output_format: mem_res.output_format,
                kept_original: mem_res.kept_original,
                resized: mem_res.resized,
                exif_rotated: false,
                srgb_converted: false,
                content_type: mem_res.content_type,
                used_quality: mem_res.used_quality,
                measured_dssim: None,
                watermark_applied: mem_res.watermark_applied,
                srcset_variants: Vec::new(),
                srcset_attr: None,
                status,
                error: None,
                duration_ms: started.elapsed().as_millis(),
            });
        }

        let exif_ori = read_exif_orientation(&original_bytes);
        let copyright_meta = if clean_opts.preserve_copyright {
            Some(read_copyright_metadata(&original_bytes))
        } else {
            None
        };
        let copyright_ref = copyright_meta.as_ref().filter(|m| !m.is_empty());

        let (decoded, meta) = color::decode_with_metadata(&original_bytes)?;
        let (oriented, exif_rotated) =
            apply_exif_and_decoder_orientation(decoded, exif_ori, meta.decoder_orientation);

        let (color_normalized, srgb_converted) = if clean_opts.normalize_srgb {
            color::normalize_to_srgb(oriented, meta.icc_profile.as_deref())
        } else {
            (oriented, false)
        };

        let analysis = visual::classify_image_content(&color_normalized);
        let target_fmt = resolve_target_format(
            clean_opts.output_format,
            source_fmt,
            color_normalized.color().has_alpha(),
            analysis.content_type,
        );

        // Keep master before watermark for crisp srcset scaling
        let (master_img, did_resize) = resize_if_needed(color_normalized, clean_opts.max_width)?;
        let (watermarked_main, watermark_applied) =
            watermark::apply_watermark(master_img.clone(), &clean_opts.watermark)?;

        let (encoded_bytes, used_quality, measured_dssim) = encode_with_strategy(
            &watermarked_main,
            target_fmt,
            &clean_opts,
            analysis.content_type,
            copyright_ref,
        )?;

        let same_format = matches!(
            (source_fmt, target_fmt),
            (DetectedFormat::Jpeg, TargetFormat::Jpeg)
                | (DetectedFormat::Png, TargetFormat::Png)
                | (DetectedFormat::Webp, TargetFormat::Webp)
                | (DetectedFormat::Avif, TargetFormat::Avif)
        );

        let compressed_size = encoded_bytes.len() as u64;
        let has_visual_transform =
            did_resize || watermark_applied || exif_rotated || srgb_converted;
        let should_keep_original =
            same_format && !has_visual_transform && compressed_size >= original_size;

        let (final_bytes_size, out_path_buf, out_file_name, kept_original, status) =
            if should_keep_original {
                let out_path = if clean_opts.overwrite_original {
                    input_path.to_path_buf()
                } else {
                    let dst = out_dir.join(&file_name);
                    fs::write(&dst, &original_bytes).map_err(|e| {
                        format!("Failed to copy original image to output folder: {e}")
                    })?;
                    dst
                };
                (
                    original_size,
                    out_path,
                    file_name.clone(),
                    true,
                    "kept_original".to_string(),
                )
            } else {
                let target_name = format!("{stem}.{}", target_fmt.extension());
                let out_path = out_dir.join(&target_name);
                fs::write(&out_path, &encoded_bytes)
                    .map_err(|e| format!("Failed to write optimized image: {e}"))?;
                (
                    compressed_size,
                    out_path,
                    target_name,
                    false,
                    "ok".to_string(),
                )
            };

        // Responsive srcset export
        let mut srcset_variants = Vec::new();
        let mut srcset_attr = None;
        if clean_opts.srcset_enabled {
            let main_w = watermarked_main.width();
            for &w in &clean_opts.srcset_widths {
                if w == 0 || w >= main_w {
                    continue;
                }
                let scaled = resize_to_width(&master_img, w)?;
                let (wm_variant, _) =
                    watermark::apply_watermark(scaled, &clean_opts.watermark)?;
                let (variant_bytes, _, _) = encode_with_strategy(
                    &wm_variant,
                    target_fmt,
                    &clean_opts,
                    analysis.content_type,
                    copyright_ref,
                )?;
                let variant_name = format!("{stem}-{w}w.{}", target_fmt.extension());
                let variant_path = out_dir.join(&variant_name);
                fs::write(&variant_path, &variant_bytes).map_err(|e| {
                    format!("Failed to write srcset variant {}: {e}", variant_path.display())
                })?;

                srcset_variants.push(SrcsetVariant {
                    width: wm_variant.width(),
                    height: wm_variant.height(),
                    file_name: variant_name,
                    output_path: variant_path.to_string_lossy().to_string(),
                    size: variant_bytes.len() as u64,
                });
            }

            if !srcset_variants.is_empty() {
                let mut parts: Vec<String> = srcset_variants
                    .iter()
                    .map(|v| format!("{} {}w", v.file_name, v.width))
                    .collect();
                parts.push(format!("{out_file_name} {main_w}w"));
                srcset_attr = Some(parts.join(", "));
            }
        }

        let saved_bytes = original_size as i64 - final_bytes_size as i64;
        let saved_percent = if original_size > 0 {
            (saved_bytes as f64 / original_size as f64) * 100.0
        } else {
            0.0
        };

        Ok(FileProcessResult {
            file_name: file_name.clone(),
            input_path: input_str.clone(),
            output_path: out_path_buf.to_string_lossy().to_string(),
            original_size,
            new_size: final_bytes_size,
            saved_bytes,
            saved_percent,
            original_format: source_fmt.as_str().to_string(),
            output_format: target_fmt.as_str().to_string(),
            kept_original,
            resized: did_resize,
            exif_rotated,
            srgb_converted,
            content_type: analysis.content_type.as_str().to_string(),
            used_quality,
            measured_dssim,
            watermark_applied,
            srcset_variants,
            srcset_attr,
            status,
            error: None,
            duration_ms: started.elapsed().as_millis(),
        })
    };

    match run() {
        Ok(res) => res,
        Err(err_msg) => {
            let original_size = fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
            FileProcessResult {
                file_name,
                input_path: input_str,
                output_path: String::new(),
                original_size,
                new_size: original_size,
                saved_bytes: 0,
                saved_percent: 0.0,
                original_format: "UNKNOWN".to_string(),
                output_format: "UNKNOWN".to_string(),
                kept_original: false,
                resized: false,
                exif_rotated: false,
                srgb_converted: false,
                content_type: "unknown".to_string(),
                used_quality: 0,
                measured_dssim: None,
                watermark_applied: false,
                srcset_variants: Vec::new(),
                srcset_attr: None,
                status: "error".to_string(),
                error: Some(err_msg),
                duration_ms: started.elapsed().as_millis(),
            }
        }
    }
}

fn bytes_to_data_url(bytes: &[u8], mime: &str) -> String {
    format!("data:{mime};base64,{}", BASE64_STANDARD.encode(bytes))
}

fn image_to_preview_data_url(path: &Path, apply_exif: bool) -> Result<(String, u32, u32), String> {
    let bytes = fs::read(path)
        .map_err(|e| format!("Failed to read preview image {}: {e}", path.display()))?;

    if svg_opt::is_svg(&bytes, Some(path)) {
        return Ok((bytes_to_data_url(&bytes, "image/svg+xml"), 800, 600));
    }

    if is_avif_bytes(&bytes)
        || path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("avif"))
    {
        return Ok((bytes_to_data_url(&bytes, "image/avif"), 800, 600));
    }

    let exif_ori = if apply_exif {
        read_exif_orientation(&bytes)
    } else {
        None
    };

    let (decoded, meta) = color::decode_with_metadata(&bytes)?;
    let (oriented, rotated) = if apply_exif {
        apply_exif_and_decoder_orientation(decoded, exif_ori, meta.decoder_orientation)
    } else {
        (decoded, false)
    };

    let w = oriented.width();
    let h = oriented.height();
    let web_mime = match image::guess_format(&bytes) {
        Ok(ImageFormat::Jpeg) => Some("image/jpeg"),
        Ok(ImageFormat::Png) => Some("image/png"),
        Ok(ImageFormat::WebP) => Some("image/webp"),
        Ok(ImageFormat::Gif) => Some("image/gif"),
        _ => None,
    };

    if !rotated {
        if let Some(mime) = web_mime {
            return Ok((bytes_to_data_url(&bytes, mime), w, h));
        }
    }

    let png_bytes = encode_lossless_png_raw(&oriented)?;
    Ok((bytes_to_data_url(&png_bytes, "image/png"), w, h))
}

/// Builds Before/After Base64 data URLs for the interactive comparison + zoom modal.
pub fn build_comparison_preview(
    input_path: &Path,
    output_path: &Path,
) -> Result<ComparisonPreview, String> {
    let (before_data_url, before_width, before_height) =
        image_to_preview_data_url(input_path, true)?;
    let (after_data_url, after_width, after_height) =
        image_to_preview_data_url(output_path, false)?;

    Ok(ComparisonPreview {
        before_data_url,
        after_data_url,
        before_width,
        before_height,
        after_width,
        after_height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rgb_image(w: u32, h: u32) -> DynamicImage {
        let mut img = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.put_pixel(
                    x,
                    y,
                    image::Rgb([(x * 7) as u8, (y * 11) as u8, ((x + y) * 3) as u8]),
                );
            }
        }
        DynamicImage::ImageRgb8(img)
    }

    #[test]
    fn encodes_jpeg_png_webp_avif_and_preserves_copyright() {
        let img = sample_rgb_image(32, 32);
        let meta = CopyrightMetadata {
            artist: Some("RustPix".to_string()),
            copyright: Some("2026".to_string()),
        };

        let jpg = encode_jpeg_mozjpeg(&img, 80, Some(&meta)).unwrap();
        assert!(jpg.starts_with(&[0xFF, 0xD8]));
        assert!(jpg.windows(9).any(|w| w == b"Copyright"));

        let png_bytes = encode_png_quant_oxipng(&img, 80, 2, Some(&meta)).unwrap();
        assert!(png_bytes.starts_with(&[0x89, b'P', b'N', b'G']));

        let webp_bytes = encode_webp(&img, 80).unwrap();
        assert!(webp_bytes.starts_with(b"RIFF"));

        let avif_bytes = encode_avif(&img, 75).unwrap();
        assert!(is_avif_bytes(&avif_bytes));
    }

    #[test]
    fn in_memory_pipeline_handles_png_to_webp() {
        let img = sample_rgb_image(24, 24);
        let png_raw = encode_lossless_png_raw(&img).unwrap();
        let mut cfg = AppConfig::default();
        cfg.output_format = OutputFormat::Webp;
        cfg.quality = 80;
        let res = optimize_bytes_in_memory(&png_raw, None, &cfg).unwrap();
        assert_eq!(res.output_format, "WebP");
        assert!(res.bytes.starts_with(b"RIFF"));
    }
}
