use crate::color;
use crate::config::{
    effective_dedicated_output_dir, AppConfig, OutputFormat, OutputMode, ResizeMode,
    DEFAULT_DEDICATED_OUTPUT_DIR_NAME,
};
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
use serde::{Deserialize, Serialize};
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
    Heic,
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
            Self::Heic => "HEIC",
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
    pub cropped: bool,
    pub trimmed: bool,
    #[allow(dead_code)]
    pub exif_rotated: bool,
    #[allow(dead_code)]
    pub srgb_converted: bool,
    pub watermark_applied: bool,
    pub width: u32,
    pub height: u32,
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

#[derive(Debug, Clone, Serialize)]
pub struct LiveComparisonPreview {
    pub before_data_url: String,
    pub after_data_url: String,
    pub before_width: u32,
    pub before_height: u32,
    pub after_width: u32,
    pub after_height: u32,
    pub original_size: u64,
    pub new_size: u64,
    pub saved_percent: f64,
    pub output_format: String,
    pub used_quality: u8,
    pub measured_dssim: Option<f64>,
    pub kept_original: bool,
    pub content_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScannedImageItem {
    pub file_name: String,
    pub input_path: String,
    pub original_size: u64,
    pub original_format: String,
    pub rel_dir: Option<String>,
    pub source_root: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExifTagEntry {
    pub tag: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImageMetadataInfo {
    pub file_name: String,
    pub file_size: u64,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
    pub has_icc: bool,
    pub icc_size: usize,
    pub orientation: Option<u32>,
    pub has_gps: bool,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub date_taken: Option<String>,
    pub artist: Option<String>,
    pub copyright: Option<String>,
    pub tags: Vec<ExifTagEntry>,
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
    pub cropped: bool,
    pub trimmed: bool,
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
        "jpg"
            | "jpeg"
            | "png"
            | "webp"
            | "avif"
            | "heic"
            | "heif"
            | "bmp"
            | "tif"
            | "tiff"
            | "gif"
            | "svg"
    )
}

fn guess_format_label_from_ext(path: &Path) -> String {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => "JPEG".to_string(),
        Some("png") => "PNG".to_string(),
        Some("webp") => "WEBP".to_string(),
        Some("avif") => "AVIF".to_string(),
        Some("heic" | "heif") => "HEIC".to_string(),
        Some("gif") => "GIF".to_string(),
        Some("svg") => "SVG".to_string(),
        Some("bmp") => "BMP".to_string(),
        Some("tif" | "tiff") => "TIFF".to_string(),
        _ => "IMAGE".to_string(),
    }
}

fn normalize_compare_path(path: &Path) -> PathBuf {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = resolved.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{stripped}"))
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        resolved
    }
}

fn paths_refer_same(a: &Path, b: &Path) -> bool {
    let pa = normalize_compare_path(a);
    let pb = normalize_compare_path(b);
    #[cfg(windows)]
    {
        pa.to_string_lossy()
            .eq_ignore_ascii_case(&pb.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        pa == pb
    }
}

fn is_same_or_inside(path: &Path, dir: &Path) -> bool {
    let p = normalize_compare_path(path);
    let d = normalize_compare_path(dir);
    #[cfg(windows)]
    {
        let ps = p.to_string_lossy().to_ascii_lowercase();
        let ds = d.to_string_lossy().to_ascii_lowercase();
        let ds_trimmed = ds.trim_end_matches(['\\', '/']);
        if ps == ds_trimmed {
            return true;
        }
        ps.starts_with(&format!("{ds_trimmed}\\")) || ps.starts_with(&format!("{ds_trimmed}/"))
    }
    #[cfg(not(windows))]
    {
        p == d || p.starts_with(&d)
    }
}

/// Scans files and folders recursively without writing anything to disk.
/// Excludes `rustpix_output`, `rustpix_favicons`, `RustPix_Output`, and any active `exclude_dir`.
pub fn collect_scanned_images(
    input_paths: &[String],
    exclude_dir: Option<&Path>,
) -> Vec<ScannedImageItem> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();

    for raw in input_paths {
        let path = PathBuf::from(raw);
        if path.is_file() {
            if let Some(ex) = exclude_dir {
                if is_same_or_inside(&path, ex) {
                    continue;
                }
            }
            if is_supported_image(&path) && seen.insert(normalize_compare_path(&path)) {
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image")
                    .to_string();
                let original_size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                items.push(ScannedImageItem {
                    file_name,
                    input_path: path.to_string_lossy().to_string(),
                    original_size,
                    original_format: guess_format_label_from_ext(&path),
                    rel_dir: None,
                    source_root: None,
                });
            }
        } else if path.is_dir() {
            if let Some(ex) = exclude_dir {
                if is_same_or_inside(&path, ex) {
                    continue;
                }
            }
            let root_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            let root_str = path.to_string_lossy().to_string();

            let walker = WalkDir::new(&path)
                .follow_links(false)
                .into_iter()
                .filter_entry(|entry| {
                    if entry.file_type().is_dir() {
                        let name = entry.file_name().to_string_lossy();
                        if name == OUTPUT_SUBDIR
                            || name == "rustpix_favicons"
                            || name == DEFAULT_DEDICATED_OUTPUT_DIR_NAME
                        {
                            return false;
                        }
                        if let Some(ex) = exclude_dir {
                            if is_same_or_inside(entry.path(), ex) {
                                return false;
                            }
                        }
                        true
                    } else {
                        true
                    }
                });

            for entry in walker.flatten() {
                let p = entry.path();
                if entry.file_type().is_file() && is_supported_image(p) {
                    let key = normalize_compare_path(p);
                    if seen.insert(key) {
                        let sub_rel = p
                            .parent()
                            .and_then(|par| par.strip_prefix(&path).ok())
                            .filter(|r| !r.as_os_str().is_empty())
                            .map(|r| r.to_path_buf());
                        let combined_rel = match (&root_name, &sub_rel) {
                            (Some(rn), Some(sr)) => Some(rn.join(sr)),
                            (Some(rn), None) => Some(rn.clone()),
                            (None, Some(sr)) => Some(sr.clone()),
                            (None, None) => None,
                        };
                        let file_name = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image")
                            .to_string();
                        let original_size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                        items.push(ScannedImageItem {
                            file_name,
                            input_path: p.to_string_lossy().to_string(),
                            original_size,
                            original_format: guess_format_label_from_ext(p),
                            rel_dir: combined_rel.map(|r| r.to_string_lossy().to_string()),
                            source_root: Some(root_str.clone()),
                        });
                    }
                }
            }
        }
    }

    items
}

/// Expands input file and directory paths recursively into a deduplicated list of image files.
/// Skips `rustpix_output` directories to avoid re-processing already optimized outputs.
pub fn collect_image_files(input_paths: &[String]) -> Vec<PathBuf> {
    collect_scanned_images(input_paths, None)
        .into_iter()
        .map(|item| PathBuf::from(item.input_path))
        .collect()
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

/// Resizes an image proportionally to exact `(target_w, target_h)` using SIMD Lanczos3.
fn resize_to_exact(img: &DynamicImage, target_w: u32, target_h: u32) -> Result<DynamicImage, String> {
    let src_w = img.width();
    let src_h = img.height();
    if target_w == 0 || target_h == 0 || src_w == 0 || src_h == 0 || (src_w == target_w && src_h == target_h) {
        return Ok(img.clone());
    }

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
    resize_to_exact(img, target_w, target_h)
}

/// Automatically trims uniform outer transparent or solid color borders.
fn auto_trim_borders(img: DynamicImage) -> (DynamicImage, bool) {
    let w = img.width();
    let h = img.height();
    if w < 4 || h < 4 {
        return (img, false);
    }

    let rgba = img.to_rgba8();
    let has_alpha = img.color().has_alpha();
    let corner = rgba.get_pixel(0, 0).0;
    let trim_transparent = has_alpha && corner[3] <= 8;

    let is_bg = |px: [u8; 4]| -> bool {
        if trim_transparent {
            px[3] <= 8
        } else if has_alpha && px[3] <= 8 {
            true
        } else {
            px[0].abs_diff(corner[0]) <= 6
                && px[1].abs_diff(corner[1]) <= 6
                && px[2].abs_diff(corner[2]) <= 6
        }
    };

    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found_fg = false;

    for y in 0..h {
        for x in 0..w {
            if !is_bg(rgba.get_pixel(x, y).0) {
                found_fg = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if !found_fg {
        return (img, false);
    }
    let crop_w = max_x - min_x + 1;
    let crop_h = max_y - min_y + 1;
    if crop_w == w && crop_h == h {
        return (img, false);
    }
    (img.crop_imm(min_x, min_y, crop_w, crop_h), true)
}

/// Center-crops an image to a target `"W:H"` aspect ratio.
fn crop_to_aspect(img: DynamicImage, aspect: Option<&str>) -> (DynamicImage, bool) {
    let Some(raw) = aspect.map(str::trim).filter(|s| !s.is_empty()) else {
        return (img, false);
    };
    let Some((aw_s, ah_s)) = raw.split_once(':') else {
        return (img, false);
    };
    let (Ok(aw), Ok(ah)) = (aw_s.trim().parse::<f64>(), ah_s.trim().parse::<f64>()) else {
        return (img, false);
    };
    if aw <= 0.0 || ah <= 0.0 {
        return (img, false);
    }

    let w = img.width();
    let h = img.height();
    if w < 2 || h < 2 {
        return (img, false);
    }

    let target_ratio = aw / ah;
    let curr_ratio = w as f64 / h as f64;
    if (curr_ratio - target_ratio).abs() < 0.002 {
        return (img, false);
    }

    let (crop_w, crop_h) = if curr_ratio > target_ratio {
        let cw = ((h as f64) * target_ratio).round().max(1.0) as u32;
        (cw.min(w), h)
    } else {
        let ch = ((w as f64) / target_ratio).round().max(1.0) as u32;
        (w, ch.min(h))
    };

    if crop_w == w && crop_h == h {
        return (img, false);
    }
    let ox = (w - crop_w) / 2;
    let oy = (h - crop_h) / 2;
    (img.crop_imm(ox, oy, crop_w, crop_h), true)
}

/// High-speed Lanczos3 SIMD resize down according to `max_width`, `max_height`, and `ResizeMode`.
fn resize_with_bounds(
    img: DynamicImage,
    max_width: Option<u32>,
    max_height: Option<u32>,
    mode: ResizeMode,
) -> Result<(DynamicImage, bool), String> {
    let src_w = img.width();
    let src_h = img.height();
    if src_w == 0 || src_h == 0 {
        return Ok((img, false));
    }

    let mw = max_width.filter(|&v| v > 0);
    let mh = max_height.filter(|&v| v > 0);

    let scale = match mode {
        ResizeMode::LongestEdge => {
            let limit = mw.or(mh);
            let Some(max_edge) = limit else {
                return Ok((img, false));
            };
            let longest = src_w.max(src_h);
            if longest <= max_edge {
                return Ok((img, false));
            }
            max_edge as f64 / longest as f64
        }
        ResizeMode::Fit => {
            let sx = mw.map_or(1.0, |w| if src_w > w { w as f64 / src_w as f64 } else { 1.0 });
            let sy = mh.map_or(1.0, |h| if src_h > h { h as f64 / src_h as f64 } else { 1.0 });
            let s = sx.min(sy);
            if s >= 1.0 {
                return Ok((img, false));
            }
            s
        }
    };

    let target_w = ((src_w as f64) * scale).round().max(1.0) as u32;
    let target_h = ((src_h as f64) * scale).round().max(1.0) as u32;
    if target_w >= src_w && target_h >= src_h {
        return Ok((img, false));
    }

    let resized = resize_to_exact(&img, target_w, target_h)?;
    Ok((resized, true))
}

fn parse_hex_rgb(hex: &str) -> [u8; 3] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        ) {
            return [r, g, b];
        }
    }
    [255, 255, 255]
}

/// Converts an image into tightly packed RGB24 bytes, compositing alpha over `bg_rgb`.
fn to_rgb24_composited(img: &DynamicImage, bg_rgb: [u8; 3]) -> (Vec<u8>, usize, usize) {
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
        let r = ((px[0] as u16 * a + bg_rgb[0] as u16 * inv) / 255) as u8;
        let g = ((px[1] as u16 * a + bg_rgb[1] as u16 * inv) / 255) as u8;
        let b = ((px[2] as u16 * a + bg_rgb[2] as u16 * inv) / 255) as u8;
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
    bg_rgb: [u8; 3],
    copyright_meta: Option<&CopyrightMetadata>,
) -> Result<Vec<u8>, String> {
    let (rgb, w, h) = to_rgb24_composited(img, bg_rgb);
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
    bg_rgb: [u8; 3],
    copyright_meta: Option<&CopyrightMetadata>,
) -> Result<Vec<u8>, String> {
    match target_fmt {
        TargetFormat::Jpeg => encode_jpeg_mozjpeg(img, quality, bg_rgb, copyright_meta),
        TargetFormat::Png => encode_png_quant_oxipng(img, quality, png_preset, copyright_meta),
        TargetFormat::Webp => encode_webp(img, quality),
        TargetFormat::Avif => encode_avif(img, quality),
        TargetFormat::Gif | TargetFormat::Svg => {
            Err("Internal encode_target does not handle vector or animated GIF directly".to_string())
        }
    }
}

/// Binary searches quality `[10..=95]` to find the highest quality whose output stays `<= target_bytes`.
fn encode_to_target_size(
    img: &DynamicImage,
    target_fmt: TargetFormat,
    target_bytes: usize,
    png_preset: u8,
    bg_rgb: [u8; 3],
    copyright_meta: Option<&CopyrightMetadata>,
) -> Result<(Vec<u8>, u8), String> {
    let mut lo: u8 = 10;
    let mut hi: u8 = 95;
    let mut best_fit: Option<(Vec<u8>, u8)> = None;
    let mut smallest_fallback: Option<(Vec<u8>, u8)> = None;

    for _ in 0..7 {
        if lo > hi {
            break;
        }
        let mid = lo + (hi - lo) / 2;
        let bytes = encode_target(img, target_fmt, mid, png_preset, bg_rgb, copyright_meta)?;

        let replace_smallest = smallest_fallback
            .as_ref()
            .map_or(true, |(b, _)| bytes.len() < b.len());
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

    best_fit
        .or(smallest_fallback)
        .ok_or_else(|| "Target size search did not produce encoded bytes".to_string())
}

fn encode_with_strategy(
    img: &DynamicImage,
    target_fmt: TargetFormat,
    options: &AppConfig,
    content_type: ImageContentType,
    copyright_meta: Option<&CopyrightMetadata>,
) -> Result<(Vec<u8>, u8, Option<f64>), String> {
    let bg_rgb = parse_hex_rgb(&options.jpeg_bg_color);

    if let Some(target_kb) = options.target_size_kb.filter(|&k| k > 0) {
        let target_bytes = (target_kb as usize).saturating_mul(1024);
        let (bytes, q) = encode_to_target_size(
            img,
            target_fmt,
            target_bytes,
            options.png_preset,
            bg_rgb,
            copyright_meta,
        )?;
        return Ok((bytes, q, None));
    }

    if options.dssim_enabled && target_fmt != TargetFormat::Avif {
        let effective_target = match content_type {
            ImageContentType::Graphic => (options.dssim_target * 0.75).max(0.0005),
            ImageContentType::Photo => options.dssim_target,
        };
        let search = visual::find_optimal_quality_dssim(img, effective_target, 40, 95, |q| {
            encode_target(img, target_fmt, q, options.png_preset, bg_rgb, copyright_meta)
        })?;
        Ok((search.bytes, search.chosen_quality, Some(search.measured_dssim)))
    } else {
        let bytes = encode_target(
            img,
            target_fmt,
            options.quality,
            options.png_preset,
            bg_rgb,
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

    if color::is_heic_bytes(bytes) {
        return DetectedFormat::Heic;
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
        Some("heic" | "heif") => DetectedFormat::Heic,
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
            DetectedFormat::Heic | DetectedFormat::Other => {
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
            cropped: false,
            trimmed: false,
            exif_rotated: false,
            srgb_converted: false,
            watermark_applied: false,
            width: 800,
            height: 600,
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
            cropped: false,
            trimmed: false,
            exif_rotated: false,
            srgb_converted: false,
            watermark_applied,
            width: 0,
            height: 0,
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

    let (trimmed_img, did_trim) = if clean_opts.auto_trim {
        auto_trim_borders(color_normalized)
    } else {
        (color_normalized, false)
    };

    let (cropped_img, did_crop) = crop_to_aspect(trimmed_img, clean_opts.crop_aspect.as_deref());

    let analysis = visual::classify_image_content(&cropped_img);
    let target_fmt = resolve_target_format(
        clean_opts.output_format,
        source_fmt,
        cropped_img.color().has_alpha(),
        analysis.content_type,
    );

    let (master_img, did_resize) = resize_with_bounds(
        cropped_img,
        clean_opts.max_width,
        clean_opts.max_height,
        clean_opts.resize_mode,
    )?;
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
    let has_visual_transform =
        did_resize || did_crop || did_trim || watermark_applied || exif_rotated || srgb_converted;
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
        cropped: did_crop,
        trimmed: did_trim,
        exif_rotated,
        srgb_converted,
        watermark_applied,
        width: watermarked_main.width(),
        height: watermarked_main.height(),
    })
}

fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output");
    let tmp_path = parent.join(format!("{fname}.rustpix.tmp"));
    fs::write(&tmp_path, bytes)
        .map_err(|e| format!("Failed to write temporary output {}: {e}", tmp_path.display()))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "Failed to finalize output file {}: {err}",
            path.display()
        ));
    }
    Ok(())
}

fn ensure_non_overwriting_path(
    out_path: PathBuf,
    input_path: &Path,
    allow_overwrite: bool,
) -> PathBuf {
    if allow_overwrite || !paths_refer_same(&out_path, input_path) {
        return out_path;
    }
    let parent = out_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = out_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");
    let ext = out_path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let suffix_ext = if ext.is_empty() {
        String::new()
    } else {
        format!(".{ext}")
    };
    let candidate = parent.join(format!("{stem}-opt{suffix_ext}"));
    if !paths_refer_same(&candidate, input_path) && !candidate.exists() {
        return candidate;
    }
    for idx in 2..10_000 {
        let numbered = parent.join(format!("{stem}-opt-{idx}{suffix_ext}"));
        if !paths_refer_same(&numbered, input_path) && !numbered.exists() {
            return numbered;
        }
    }
    candidate
}

fn resolve_output_dir(
    input_path: &Path,
    options: &AppConfig,
    rel_dir: Option<&Path>,
    source_root: Option<&Path>,
) -> Result<PathBuf, String> {
    let parent = input_path
        .parent()
        .ok_or_else(|| format!("Invalid file path (no parent): {}", input_path.display()))?;

    let mode = if options.overwrite_original || options.output_mode == OutputMode::Overwrite {
        OutputMode::Overwrite
    } else {
        options.output_mode
    };

    let dir = match mode {
        OutputMode::Overwrite => return Ok(parent.to_path_buf()),
        OutputMode::Dedicated => {
            let mut base = effective_dedicated_output_dir(options);
            if options.preserve_folder_structure {
                if let Some(rel) = rel_dir {
                    if !rel.as_os_str().is_empty() {
                        base = base.join(rel);
                    }
                }
            }
            base
        }
        OutputMode::Sibling => {
            if let Some(root) = source_root {
                let root_name = root
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("images");
                let sibling_base = root
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(format!("{root_name}_optimized"));
                let sub = parent
                    .strip_prefix(root)
                    .ok()
                    .filter(|r| !r.as_os_str().is_empty());
                if options.preserve_folder_structure {
                    match sub {
                        Some(s) => sibling_base.join(s),
                        None => sibling_base,
                    }
                } else {
                    sibling_base
                }
            } else {
                parent.join(OUTPUT_SUBDIR)
            }
        }
    };

    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create output directory {}: {e}", dir.display()))?;
    Ok(dir)
}

fn format_output_stem(pattern: &str, stem: &str, w: u32, h: u32, ext: &str) -> String {
    let raw = if pattern.trim().is_empty() {
        stem.to_string()
    } else {
        pattern
            .replace("{name}", stem)
            .replace("{w}", &w.to_string())
            .replace("{h}", &h.to_string())
            .replace("{fmt}", ext)
    };
    let sanitized: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let trimmed = sanitized.trim();
    if trimmed.is_empty() {
        stem.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Runs the complete image optimization pipeline on a single file (no relative subfolder prefix).
pub fn process_single_image(input_path: &Path, options: &AppConfig) -> FileProcessResult {
    process_single_image_with_context(input_path, None, None, options)
}

/// Runs the complete image optimization pipeline with full relative directory and source root context.
pub fn process_single_image_with_context(
    input_path: &Path,
    rel_dir: Option<&Path>,
    source_root: Option<&Path>,
    options: &AppConfig,
) -> FileProcessResult {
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
        let out_dir = resolve_output_dir(input_path, &clean_opts, rel_dir, source_root)?;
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
                    let dst = ensure_non_overwriting_path(
                        out_dir.join(&file_name),
                        input_path,
                        false,
                    );
                    fs::write(&dst, &original_bytes).map_err(|e| {
                        format!("Failed to copy original image to output folder: {e}")
                    })?;
                    dst
                };
                (out_path, "kept_original".to_string())
            } else {
                let out_stem = format_output_stem(
                    &clean_opts.rename_pattern,
                    stem,
                    mem_res.width,
                    mem_res.height,
                    &mem_res.extension,
                );
                let target_name = format!("{out_stem}.{}", mem_res.extension);
                let out_path = ensure_non_overwriting_path(
                    out_dir.join(&target_name),
                    input_path,
                    clean_opts.overwrite_original,
                );
                if paths_refer_same(&out_path, input_path) {
                    write_file_atomic(&out_path, &mem_res.bytes)?;
                } else {
                    fs::write(&out_path, &mem_res.bytes)
                        .map_err(|e| format!("Failed to write optimized image: {e}"))?;
                }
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
                cropped: mem_res.cropped,
                trimmed: mem_res.trimmed,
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

        let (trimmed_img, did_trim) = if clean_opts.auto_trim {
            auto_trim_borders(color_normalized)
        } else {
            (color_normalized, false)
        };

        let (cropped_img, did_crop) =
            crop_to_aspect(trimmed_img, clean_opts.crop_aspect.as_deref());

        let analysis = visual::classify_image_content(&cropped_img);
        let target_fmt = resolve_target_format(
            clean_opts.output_format,
            source_fmt,
            cropped_img.color().has_alpha(),
            analysis.content_type,
        );

        // Keep master before watermark for crisp srcset scaling
        let (master_img, did_resize) = resize_with_bounds(
            cropped_img,
            clean_opts.max_width,
            clean_opts.max_height,
            clean_opts.resize_mode,
        )?;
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
            did_resize || did_crop || did_trim || watermark_applied || exif_rotated || srgb_converted;
        let should_keep_original =
            same_format && !has_visual_transform && compressed_size >= original_size;

        let out_stem = format_output_stem(
            &clean_opts.rename_pattern,
            stem,
            watermarked_main.width(),
            watermarked_main.height(),
            target_fmt.extension(),
        );

        let (final_bytes_size, out_path_buf, out_file_name, kept_original, status) =
            if should_keep_original {
                let out_path = if clean_opts.overwrite_original {
                    input_path.to_path_buf()
                } else {
                    let dst = ensure_non_overwriting_path(
                        out_dir.join(&file_name),
                        input_path,
                        false,
                    );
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
                let target_name = format!("{out_stem}.{}", target_fmt.extension());
                let out_path = ensure_non_overwriting_path(
                    out_dir.join(&target_name),
                    input_path,
                    clean_opts.overwrite_original,
                );
                if paths_refer_same(&out_path, input_path) {
                    write_file_atomic(&out_path, &encoded_bytes)?;
                } else {
                    fs::write(&out_path, &encoded_bytes)
                        .map_err(|e| format!("Failed to write optimized image: {e}"))?;
                }
                let final_name = out_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(&target_name)
                    .to_string();
                (
                    compressed_size,
                    out_path,
                    final_name,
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
                let variant_name = format!("{out_stem}-{w}w.{}", target_fmt.extension());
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
            cropped: did_crop,
            trimmed: did_trim,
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
                cropped: false,
                trimmed: false,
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

pub fn bytes_to_data_url(bytes: &[u8], mime: &str) -> String {
    format!("data:{mime};base64,{}", BASE64_STANDARD.encode(bytes))
}

pub fn file_to_data_url(path: &Path) -> Result<String, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("Không thể đọc file {}: {e}", path.display()))?;
    let mime = match detect_source_format(&bytes, Some(path)) {
        DetectedFormat::Jpeg => "image/jpeg",
        DetectedFormat::Png => "image/png",
        DetectedFormat::Webp => "image/webp",
        DetectedFormat::Avif => "image/avif",
        DetectedFormat::Gif => "image/gif",
        DetectedFormat::Svg => "image/svg+xml",
        _ => "application/octet-stream",
    };
    Ok(bytes_to_data_url(&bytes, mime))
}

pub fn inspect_image_metadata(path: &Path) -> Result<ImageMetadataInfo, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("Không thể đọc ảnh {}: {e}", path.display()))?;
    let file_size = bytes.len() as u64;
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();
    let fmt = detect_source_format(&bytes, Some(path));

    let mut width = 0u32;
    let mut height = 0u32;
    let mut has_alpha = false;
    let mut icc_size = 0usize;

    if fmt != DetectedFormat::Svg {
        if let Ok((img, meta)) = color::decode_with_metadata(&bytes) {
            width = img.width();
            height = img.height();
            has_alpha = img.color().has_alpha();
            icc_size = meta.icc_profile.map_or(0, |b| b.len());
        }
    }

    let mut orientation = None;
    let mut has_gps = false;
    let mut camera_make = None;
    let mut camera_model = None;
    let mut date_taken = None;
    let mut artist = None;
    let mut copyright = None;
    let mut tags = Vec::new();

    let mut cursor = Cursor::new(&bytes);
    if let Ok(exif) = ExifReader::new().read_from_container(&mut cursor) {
        orientation = exif
            .get_field(Tag::Orientation, In::PRIMARY)
            .and_then(|f| f.value.get_uint(0));
        has_gps = exif.get_field(Tag::GPSLatitude, In::PRIMARY).is_some()
            || exif.get_field(Tag::GPSLongitude, In::PRIMARY).is_some();

        let clean_tag = |tag: Tag| -> Option<String> {
            let f = exif.get_field(tag, In::PRIMARY)?;
            let s = f.display_value().to_string().trim().trim_matches('"').trim().to_string();
            if s.is_empty() { None } else { Some(s) }
        };

        camera_make = clean_tag(Tag::Make);
        camera_model = clean_tag(Tag::Model);
        date_taken = clean_tag(Tag::DateTimeOriginal).or_else(|| clean_tag(Tag::DateTime));
        artist = clean_tag(Tag::Artist);
        copyright = clean_tag(Tag::Copyright);

        for field in exif.fields().take(40) {
            let val = field.display_value().with_unit(&exif).to_string();
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                tags.push(ExifTagEntry {
                    tag: field.tag.to_string(),
                    value: trimmed.chars().take(160).collect(),
                });
            }
        }
    }

    Ok(ImageMetadataInfo {
        file_name,
        file_size,
        format: fmt.as_str().to_string(),
        width,
        height,
        has_alpha,
        has_icc: icc_size > 0,
        icc_size,
        orientation,
        has_gps,
        camera_make,
        camera_model,
        date_taken,
        artist,
        copyright,
        tags,
    })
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

/// Runs a pure in-memory sample optimization and returns both Before and After Base64 data URLs
/// without writing any files to disk.
pub fn build_live_comparison_preview(
    input_path: &Path,
    options: &AppConfig,
) -> Result<LiveComparisonPreview, String> {
    let raw = fs::read(input_path)
        .map_err(|e| format!("Không thể đọc ảnh {}: {e}", input_path.display()))?;
    let (before_data_url, before_width, before_height) =
        image_to_preview_data_url(input_path, true)?;
    let res = optimize_bytes_in_memory(&raw, Some(input_path), options)?;
    let after_data_url = bytes_to_data_url(&res.bytes, &res.mime_type);

    Ok(LiveComparisonPreview {
        before_data_url,
        after_data_url,
        before_width,
        before_height,
        after_width: res.width,
        after_height: res.height,
        original_size: res.original_size,
        new_size: res.new_size,
        saved_percent: res.saved_percent,
        output_format: res.output_format,
        used_quality: res.used_quality,
        measured_dssim: res.measured_dssim,
        kept_original: res.kept_original,
        content_type: res.content_type,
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

        let jpg = encode_jpeg_mozjpeg(&img, 80, [255, 255, 255], Some(&meta)).unwrap();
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

    #[test]
    fn auto_trim_crop_rename_and_target_kb_work() {
        let mut padded = RgbaImage::from_pixel(30, 30, image::Rgba([0, 0, 0, 0]));
        for y in 10..20 {
            for x in 10..20 {
                padded.put_pixel(x, y, image::Rgba([200, 40, 20, 255]));
            }
        }
        let (trimmed, did_trim) = auto_trim_borders(DynamicImage::ImageRgba8(padded));
        assert!(did_trim);
        assert_eq!((trimmed.width(), trimmed.height()), (10, 10));

        let wide = sample_rgb_image(40, 20);
        let (cropped, did_crop) = crop_to_aspect(wide, Some("1:1"));
        assert!(did_crop);
        assert_eq!((cropped.width(), cropped.height()), (20, 20));

        assert_eq!(parse_hex_rgb("#112233"), [0x11, 0x22, 0x33]);
        assert_eq!(format_output_stem("{name}_{w}x{h}", "logo", 100, 50, "webp"), "logo_100x50");

        let photo = sample_rgb_image(64, 64);
        let (bytes, q) = encode_to_target_size(
            &photo,
            TargetFormat::Jpeg,
            2048,
            2,
            [255, 255, 255],
            None,
        )
        .unwrap();
        assert!(bytes.len() <= 2048);
        assert!(q >= 10);
    }
}
