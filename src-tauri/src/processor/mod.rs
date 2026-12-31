pub mod encoders;
pub mod metadata;
pub mod paths;
pub mod preview;
pub mod transforms;

use crate::avif_dec;
use crate::color;
use crate::config::{AppConfig, OutputFormat};
use crate::gif_opt;
use crate::svg_opt;
use crate::visual::{self, ImageContentType};
use crate::watermark;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use encoders::encode_with_strategy;
use image::{DynamicImage, ImageFormat};
use metadata::{parse_svg_dimensions, read_copyright_metadata, read_exif_orientation};
use paths::{acquire_output_write_lock, format_output_stem, paths_refer_same, resolve_output_dir};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::Instant;
use transforms::{
    apply_exif_and_decoder_orientation, apply_manual_orientation, auto_trim_borders,
    crop_to_aspect, resize_with_bounds,
};

pub use metadata::{inspect_image_metadata, read_display_dimensions};
pub use paths::{
    collect_scanned_images, is_excluded_output_dir_name, is_same_or_inside, is_supported_image,
    normalize_compare_path, sanitize_rel_dir, write_file_atomic, OutputPathAllocator,
    OUTPUT_SUBDIR,
};
pub use preview::{build_comparison_preview, build_live_comparison_preview, PreviewCache};
pub use transforms::resize_to_width;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetectedFormat {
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
    pub(crate) fn as_str(self) -> &'static str {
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
pub(crate) enum TargetFormat {
    Jpeg,
    Png,
    Webp,
    Avif,
    Gif,
    Svg,
}

impl TargetFormat {
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Avif => "avif",
            Self::Gif => "gif",
            Self::Svg => "svg",
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::Webp => "WebP",
            Self::Avif => "AVIF",
            Self::Gif => "GIF",
            Self::Svg => "SVG",
        }
    }

    pub(crate) fn mime_type(self) -> &'static str {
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
pub(crate) struct CopyrightMetadata {
    pub artist: Option<String>,
    pub copyright: Option<String>,
}

impl CopyrightMetadata {
    pub(crate) fn is_empty(&self) -> bool {
        self.artist.is_none() && self.copyright.is_none()
    }

    pub(crate) fn combined_comment(&self) -> Option<String> {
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
    pub target_kb_unmet: bool,
    pub resized: bool,
    pub cropped: bool,
    pub trimmed: bool,
    #[allow(dead_code)]
    pub exif_rotated: bool,
    #[allow(dead_code)]
    pub srgb_converted: bool,
    pub watermark_applied: bool,
    pub orig_width: u32,
    pub orig_height: u32,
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
    pub thumb_data_url: String,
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
    pub target_kb_unmet: bool,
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
    pub orig_width: u32,
    pub orig_height: u32,
    pub width: u32,
    pub height: u32,
    pub kept_original: bool,
    pub target_kb_unmet: bool,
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

pub(crate) fn detect_source_format(bytes: &[u8], path: Option<&Path>) -> DetectedFormat {
    if svg_opt::is_svg(bytes, path) {
        return DetectedFormat::Svg;
    }

    if avif_dec::is_avif_bytes(bytes) {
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

pub(crate) fn resolve_target_format(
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

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_raster_from_predecoded(
    original_bytes: &[u8],
    source_fmt: DetectedFormat,
    img_after_srgb: DynamicImage,
    exif_rotated: bool,
    srgb_converted: bool,
    orig_width: u32,
    orig_height: u32,
    copyright_meta: Option<&CopyrightMetadata>,
    clean_opts: &AppConfig,
    keep_master_for_srcset: bool,
    in_batch: bool,
) -> Result<(InMemoryOptimizeResult, DynamicImage, Option<DynamicImage>), String> {
    let original_size = original_bytes.len() as u64;
    let copyright_ref = copyright_meta.filter(|m| !m.is_empty());

    let (oriented_img, did_manual_orient) = apply_manual_orientation(
        img_after_srgb,
        clean_opts.rotate_deg,
        clean_opts.flip_horizontal,
        clean_opts.flip_vertical,
    );

    let (trimmed_img, did_trim) = if clean_opts.auto_trim {
        auto_trim_borders(oriented_img)
    } else {
        (oriented_img, false)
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

    let master_copy = if keep_master_for_srcset && clean_opts.srcset_enabled {
        Some(master_img.clone())
    } else {
        None
    };

    let (watermarked_main, watermark_applied) =
        watermark::apply_watermark(master_img, &clean_opts.watermark)?;

    let (encoded_bytes, used_quality, measured_dssim, target_kb_unmet) = encode_with_strategy(
        &watermarked_main,
        target_fmt,
        clean_opts,
        analysis.content_type,
        copyright_ref,
        in_batch,
    )?;

    let same_format = matches!(
        (source_fmt, target_fmt),
        (DetectedFormat::Jpeg, TargetFormat::Jpeg)
            | (DetectedFormat::Png, TargetFormat::Png)
            | (DetectedFormat::Webp, TargetFormat::Webp)
            | (DetectedFormat::Avif, TargetFormat::Avif)
    );
    let has_visual_transform = did_resize
        || did_crop
        || did_trim
        || did_manual_orient
        || watermark_applied
        || exif_rotated
        || srgb_converted;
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

    let (final_w, final_h) = if kept_original {
        (orig_width, orig_height)
    } else {
        (watermarked_main.width(), watermarked_main.height())
    };

    let res = InMemoryOptimizeResult {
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
        target_kb_unmet,
        resized: did_resize,
        cropped: did_crop,
        trimmed: did_trim,
        exif_rotated,
        srgb_converted,
        watermark_applied,
        orig_width,
        orig_height,
        width: final_w,
        height: final_h,
    };

    Ok((res, watermarked_main, master_copy))
}

type OptimizeInternalOutput = (
    InMemoryOptimizeResult,
    Option<DynamicImage>,
    TargetFormat,
    Option<CopyrightMetadata>,
    ImageContentType,
);

#[allow(clippy::too_many_arguments)]
fn optimize_bytes_internal(
    original_bytes: &[u8],
    path_hint: Option<&Path>,
    options: &AppConfig,
    in_batch: bool,
    keep_master_for_srcset: bool,
) -> Result<OptimizeInternalOutput, String> {
    let clean_opts = options.sanitized();
    let original_size = original_bytes.len() as u64;
    let source_fmt = detect_source_format(original_bytes, path_hint);

    // 1. Vector SVG cleanup
    if source_fmt == DetectedFormat::Svg {
        let (orig_w, orig_h) = parse_svg_dimensions(original_bytes);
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
        let res = InMemoryOptimizeResult {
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
            target_kb_unmet: false,
            resized: false,
            cropped: false,
            trimmed: false,
            exif_rotated: false,
            srgb_converted: false,
            watermark_applied: false,
            orig_width: orig_w,
            orig_height: orig_h,
            width: orig_w,
            height: orig_h,
        };
        return Ok((
            res,
            None,
            TargetFormat::Svg,
            None,
            ImageContentType::Graphic,
        ));
    }

    // 2. Animated GIF (or GIF targeting Original/Auto)
    let is_gif_pipeline = source_fmt == DetectedFormat::Gif
        && (gif_opt::is_animated_gif(original_bytes)
            || matches!(
                clean_opts.output_format,
                OutputFormat::Original | OutputFormat::Auto
            ));
    if is_gif_pipeline {
        let gif_out = gif_opt::optimize_animated_gif(original_bytes, &clean_opts)?;
        let has_transform =
            gif_out.resized || gif_out.cropped || gif_out.trimmed || gif_out.watermark_applied;
        let kept_original = !has_transform && gif_out.bytes.len() as u64 >= original_size;
        let out_bytes = if kept_original {
            original_bytes.to_vec()
        } else {
            gif_out.bytes
        };
        let (final_w, final_h) = if kept_original {
            (gif_out.orig_width, gif_out.orig_height)
        } else {
            (gif_out.width, gif_out.height)
        };
        let new_size = out_bytes.len() as u64;
        let saved_percent = if original_size > 0 {
            ((original_size as i64 - new_size as i64) as f64 / original_size as f64) * 100.0
        } else {
            0.0
        };
        let res = InMemoryOptimizeResult {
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
            target_kb_unmet: false,
            resized: gif_out.resized,
            cropped: gif_out.cropped,
            trimmed: gif_out.trimmed,
            exif_rotated: false,
            srgb_converted: false,
            watermark_applied: gif_out.watermark_applied,
            orig_width: gif_out.orig_width,
            orig_height: gif_out.orig_height,
            width: final_w,
            height: final_h,
        };
        return Ok((
            res,
            None,
            TargetFormat::Gif,
            None,
            ImageContentType::Graphic,
        ));
    }

    // 3. Raster pipeline
    let exif_ori = read_exif_orientation(original_bytes);
    let copyright_meta = if clean_opts.preserve_copyright {
        Some(read_copyright_metadata(original_bytes))
    } else {
        None
    };

    let (decoded, meta) = color::decode_with_metadata(original_bytes)?;
    let (oriented, exif_rotated) =
        apply_exif_and_decoder_orientation(decoded, exif_ori, meta.decoder_orientation);
    let orig_width = oriented.width();
    let orig_height = oriented.height();

    let (color_normalized, srgb_converted) = if clean_opts.normalize_srgb {
        color::normalize_to_srgb(oriented, meta.icc_profile.as_deref())
    } else {
        (oriented, false)
    };

    let (res, _main_img, master_copy) = run_raster_from_predecoded(
        original_bytes,
        source_fmt,
        color_normalized,
        exif_rotated,
        srgb_converted,
        orig_width,
        orig_height,
        copyright_meta.as_ref(),
        &clean_opts,
        keep_master_for_srcset,
        in_batch,
    )?;

    let target_fmt = match res.output_format.as_str() {
        "JPEG" => TargetFormat::Jpeg,
        "PNG" => TargetFormat::Png,
        "WebP" => TargetFormat::Webp,
        "AVIF" => TargetFormat::Avif,
        _ => TargetFormat::Png,
    };
    let ctype = if res.content_type == "graphic" {
        ImageContentType::Graphic
    } else {
        ImageContentType::Photo
    };

    Ok((res, master_copy, target_fmt, copyright_meta, ctype))
}

/// Optimizes raw image bytes (SVG, Animated GIF, or raster images) completely in memory.
/// Used directly by the Local HTTP API (`POST /optimize`).
pub fn optimize_bytes_in_memory(
    original_bytes: &[u8],
    path_hint: Option<&Path>,
    options: &AppConfig,
) -> Result<InMemoryOptimizeResult, String> {
    let (res, _, _, _, _) =
        optimize_bytes_internal(original_bytes, path_hint, options, false, false)?;
    Ok(res)
}

/// Runs the complete image optimization pipeline on a single file (no relative subfolder prefix).
pub fn process_single_image(input_path: &Path, options: &AppConfig) -> FileProcessResult {
    process_single_image_with_context(input_path, None, None, options)
}

/// Runs the complete image optimization pipeline with preserved folder structure context.
pub fn process_single_image_with_context(
    input_path: &Path,
    rel_dir: Option<&Path>,
    source_root: Option<&Path>,
    options: &AppConfig,
) -> FileProcessResult {
    process_single_image_with_allocator(input_path, rel_dir, source_root, options, None)
}

/// Runs optimization using an optional shared `OutputPathAllocator` to prevent filename collisions across concurrent batch workers.
pub fn process_single_image_with_allocator(
    input_path: &Path,
    rel_dir: Option<&Path>,
    source_root: Option<&Path>,
    options: &AppConfig,
    allocator: Option<&OutputPathAllocator>,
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
        let out_dir = resolve_output_dir(input_path, &clean_opts, rel_dir, source_root)?;
        let stem = input_path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("Invalid file stem: {}", input_path.display()))?;

        let local_alloc;
        let alloc = match allocator {
            Some(shared) => shared,
            None => {
                local_alloc = OutputPathAllocator::new();
                &local_alloc
            }
        };

        let in_batch = allocator.is_some();
        let (mem_res, master_opt, target_fmt, copyright_meta, content_type) =
            optimize_bytes_internal(
                &original_bytes,
                Some(input_path),
                &clean_opts,
                in_batch,
                clean_opts.srcset_enabled,
            )?;

        let copyright_ref = copyright_meta.as_ref().filter(|m| !m.is_empty());

        let (out_path_buf, out_file_name, status) = if mem_res.kept_original {
            let out_path = if clean_opts.overwrite_original {
                input_path.to_path_buf()
            } else {
                let dst = alloc.allocate(out_dir.join(&file_name), input_path, false);
                let _write_lease = acquire_output_write_lock(&dst);
                fs::write(&dst, &original_bytes)
                    .map_err(|e| format!("Failed to copy original image to output folder: {e}"))?;
                dst
            };
            let final_name = out_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&file_name)
                .to_string();
            (out_path, final_name, "kept_original".to_string())
        } else {
            let out_stem = format_output_stem(
                &clean_opts.rename_pattern,
                stem,
                mem_res.width,
                mem_res.height,
                &mem_res.extension,
            );
            let target_name = format!("{out_stem}.{}", mem_res.extension);
            let out_path = alloc.allocate(
                out_dir.join(&target_name),
                input_path,
                clean_opts.overwrite_original,
            );
            {
                let _write_lease = acquire_output_write_lock(&out_path);
                if paths_refer_same(&out_path, input_path) {
                    write_file_atomic(&out_path, &mem_res.bytes)?;
                } else {
                    fs::write(&out_path, &mem_res.bytes)
                        .map_err(|e| format!("Failed to write optimized image: {e}"))?;
                }
            }
            let final_name = out_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&target_name)
                .to_string();
            (out_path, final_name, "ok".to_string())
        };

        // Responsive srcset export (for raster masters)
        let mut srcset_variants = Vec::new();
        let mut srcset_attr = None;
        if clean_opts.srcset_enabled {
            if let Some(master_img) = master_opt {
                let main_w = mem_res.width;
                let base_stem = out_path_buf
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(stem);
                for &w in &clean_opts.srcset_widths {
                    if w == 0 || w >= main_w {
                        continue;
                    }
                    let scaled = resize_to_width(&master_img, w)?;
                    let (wm_variant, _) =
                        watermark::apply_watermark(scaled, &clean_opts.watermark)?;
                    let (variant_bytes, _, _, _) = encode_with_strategy(
                        &wm_variant,
                        target_fmt,
                        &clean_opts,
                        content_type,
                        copyright_ref,
                        in_batch,
                    )?;
                    let desired_variant_name = format!("{base_stem}-{w}w.{}", mem_res.extension);
                    let variant_path =
                        alloc.allocate(out_dir.join(&desired_variant_name), input_path, false);
                    let actual_variant_name = variant_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&desired_variant_name)
                        .to_string();
                    {
                        let _write_lease = acquire_output_write_lock(&variant_path);
                        fs::write(&variant_path, &variant_bytes).map_err(|e| {
                            format!(
                                "Failed to write srcset variant {}: {e}",
                                variant_path.display()
                            )
                        })?;
                    }

                    srcset_variants.push(SrcsetVariant {
                        width: wm_variant.width(),
                        height: wm_variant.height(),
                        file_name: actual_variant_name,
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
        }

        let saved_bytes = mem_res.original_size as i64 - mem_res.new_size as i64;

        Ok(FileProcessResult {
            file_name: file_name.clone(),
            input_path: input_str.clone(),
            output_path: out_path_buf.to_string_lossy().to_string(),
            original_size: mem_res.original_size,
            new_size: mem_res.new_size,
            saved_bytes,
            saved_percent: mem_res.saved_percent,
            original_format: mem_res.original_format,
            output_format: mem_res.output_format,
            orig_width: mem_res.orig_width,
            orig_height: mem_res.orig_height,
            width: mem_res.width,
            height: mem_res.height,
            kept_original: mem_res.kept_original,
            target_kb_unmet: mem_res.target_kb_unmet,
            resized: mem_res.resized,
            cropped: mem_res.cropped,
            trimmed: mem_res.trimmed,
            exif_rotated: mem_res.exif_rotated,
            srgb_converted: mem_res.srgb_converted,
            content_type: mem_res.content_type,
            used_quality: mem_res.used_quality,
            measured_dssim: mem_res.measured_dssim,
            watermark_applied: mem_res.watermark_applied,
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
                orig_width: 0,
                orig_height: 0,
                width: 0,
                height: 0,
                kept_original: false,
                target_kb_unmet: false,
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
    let b64 = BASE64_STANDARD.encode(bytes);
    format!("data:{mime};base64,{b64}")
}

pub fn file_to_data_url(path: &Path) -> Result<String, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("Failed to read file {}: {e}", path.display()))?;
    if svg_opt::is_svg(&bytes, Some(path)) {
        return Ok(bytes_to_data_url(&bytes, "image/svg+xml"));
    }
    let mime = match image::guess_format(&bytes) {
        Ok(ImageFormat::Png) => "image/png",
        Ok(ImageFormat::Jpeg) => "image/jpeg",
        Ok(ImageFormat::WebP) => "image/webp",
        Ok(ImageFormat::Gif) => "image/gif",
        _ => "image/png",
    };
    Ok(bytes_to_data_url(&bytes, mime))
}

#[cfg(test)]
mod tests {
    use super::*;
    use encoders::{encode_avif, encode_jpeg_mozjpeg, encode_lossless_png_raw};
    use image::RgbImage;
    use std::path::PathBuf;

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

        let png = encoders::encode_png_quant_oxipng(&img, 75, 2, Some(&meta)).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));

        let webp = encoders::encode_webp(&img, 80).unwrap();
        assert_eq!(&webp[..4], b"RIFF");

        let avif = encode_avif(&img, 70, true).unwrap();
        assert!(avif_dec::is_avif_bytes(&avif));
    }

    #[test]
    fn in_memory_pipeline_handles_png_to_webp() {
        let img = sample_rgb_image(48, 48);
        let png = encode_lossless_png_raw(&img).unwrap();
        let cfg = AppConfig {
            output_format: OutputFormat::Webp,
            quality: 80,
            ..Default::default()
        };

        let res = optimize_bytes_in_memory(&png, Some(Path::new("sample.png")), &cfg).unwrap();
        assert_eq!(res.output_format, "WebP");
        assert_eq!(res.extension, "webp");
        assert_eq!(res.orig_width, 48);
        assert_eq!(res.orig_height, 48);
        assert_eq!(res.width, 48);
        assert_eq!(res.height, 48);
        assert!(!res.bytes.is_empty());
    }

    #[test]
    fn auto_trim_crop_rename_and_target_kb_work() {
        let mut img = RgbImage::from_pixel(40, 40, image::Rgb([255, 255, 255]));
        for y in 10..30 {
            for x in 10..30 {
                img.put_pixel(x, y, image::Rgb([(x * 5) as u8, 20, (y * 7) as u8]));
            }
        }
        let dyn_img = DynamicImage::ImageRgb8(img);
        let (trimmed, did_trim) = auto_trim_borders(dyn_img);
        assert!(did_trim);
        assert_eq!(trimmed.width(), 20);
        assert_eq!(trimmed.height(), 20);

        let (cropped, did_crop) = crop_to_aspect(sample_rgb_image(40, 20), Some("1:1"));
        assert!(did_crop);
        assert_eq!(cropped.width(), 20);
        assert_eq!(cropped.height(), 20);

        assert_eq!(
            format_output_stem("{name}_{w}x{h}.{fmt}", "hero", 800, 600, "webp"),
            "hero_800x600.webp"
        );

        let png = encode_lossless_png_raw(&sample_rgb_image(64, 64)).unwrap();
        let cfg = AppConfig {
            output_format: OutputFormat::Jpeg,
            target_size_kb: Some(1),
            ..Default::default()
        };
        let res = optimize_bytes_in_memory(&png, Some(Path::new("test.png")), &cfg).unwrap();
        assert_eq!(res.output_format, "JPEG");
        assert!(!res.target_kb_unmet);
    }

    #[test]
    fn sanitize_rel_dir_blocks_path_traversal() {
        let clean = sanitize_rel_dir(Path::new("../../etc/passwd/sub"));
        assert_eq!(clean, PathBuf::from("etc").join("passwd").join("sub"));
        assert!(!clean.to_string_lossy().contains(".."));
    }

    #[test]
    fn output_path_allocator_prevents_collisions_in_batch() {
        let alloc = OutputPathAllocator::new();
        let dir = Path::new("/tmp/out");
        let p1 = alloc.allocate(dir.join("hero.webp"), Path::new("/src/a/hero.png"), false);
        let p2 = alloc.allocate(dir.join("hero.webp"), Path::new("/src/b/hero.png"), false);
        let p3 = alloc.allocate(dir.join("hero.webp"), Path::new("/src/c/hero.png"), false);
        assert_eq!(p1, dir.join("hero.webp"));
        assert_eq!(p2, dir.join("hero-opt.webp"));
        assert_eq!(p3, dir.join("hero-opt-2.webp"));
    }

    #[test]
    fn write_file_atomic_preserves_target_and_replaces_cleanly() {
        let base = std::env::temp_dir().join(format!("rustpix_atomic_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let target = base.join("sample.bin");
        fs::write(&target, b"old-bytes").unwrap();
        write_file_atomic(&target, b"new-bytes").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new-bytes");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn collect_scanned_images_skips_optimized_sibling_dirs() {
        let base = std::env::temp_dir().join(format!("rustpix_scan_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let src = base.join("photos");
        let opt_dir = src.join("sub_optimized");
        fs::create_dir_all(&opt_dir).unwrap();

        let png = encode_lossless_png_raw(&sample_rgb_image(12, 12)).unwrap();
        fs::write(src.join("keep.png"), &png).unwrap();
        fs::write(opt_dir.join("skip.png"), &png).unwrap();

        let items = collect_scanned_images(&[src.to_string_lossy().into_owned()], None);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].file_name, "keep.png");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn target_kb_unmet_reports_true_when_impossible() {
        // High-entropy PRNG noise cannot compress into 1 KB even at minimum PNG quality
        let mut img = RgbImage::new(200, 200);
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        for px in img.pixels_mut() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *px = image::Rgb([
                (state & 0xff) as u8,
                ((state >> 16) & 0xff) as u8,
                ((state >> 32) & 0xff) as u8,
            ]);
        }
        let png = encode_lossless_png_raw(&DynamicImage::ImageRgb8(img)).unwrap();
        let cfg = AppConfig {
            output_format: OutputFormat::Png,
            target_size_kb: Some(1),
            ..Default::default()
        };
        let res = optimize_bytes_in_memory(&png, Some(Path::new("noise.png")), &cfg).unwrap();
        assert!(res.target_kb_unmet);
    }

    #[test]
    fn acquire_output_write_lock_serializes_concurrent_writes() {
        let base = std::env::temp_dir().join(format!("rustpix_writelock_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let target = base.join("shared.bin");

        let lease = acquire_output_write_lock(&target);
        let active = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let active_clone = std::sync::Arc::clone(&active);
        let target_clone = target.clone();

        let t = std::thread::spawn(move || {
            let _second = acquire_output_write_lock(&target_clone);
            active_clone.store(true, std::sync::atomic::Ordering::SeqCst);
        });

        std::thread::sleep(std::time::Duration::from_millis(25));
        assert!(!active.load(std::sync::atomic::Ordering::SeqCst));
        drop(lease);
        t.join().unwrap();
        assert!(active.load(std::sync::atomic::Ordering::SeqCst));

        let _ = fs::remove_dir_all(&base);
    }
}
