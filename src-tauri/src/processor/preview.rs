use crate::avif_dec;
use crate::color;
use crate::config::{AppConfig, ResizeMode};
use crate::processor::encoders::{encode_lossless_png_raw, encode_webp};
use crate::processor::metadata::{
    parse_svg_dimensions, read_copyright_metadata, read_exif_orientation,
};
use crate::processor::transforms::{apply_exif_and_decoder_orientation, resize_with_bounds};
use crate::processor::{
    bytes_to_data_url, detect_source_format, optimize_bytes_in_memory, run_raster_from_predecoded,
    ComparisonPreview, CopyrightMetadata, DetectedFormat, LiveComparisonPreview,
};
use crate::svg_opt;
use image::{DynamicImage, ImageFormat};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

const PREVIEW_CACHE_CAP: usize = 2;
const THUMB_MAX_DIM: u32 = 280;

#[derive(Clone)]
struct CachedSource {
    key: (PathBuf, u64, u64),
    raw_bytes: Arc<[u8]>,
    source_fmt: DetectedFormat,
    orig_width: u32,
    orig_height: u32,
    oriented: Arc<DynamicImage>,
    exif_rotated: bool,
    icc_profile: Option<Vec<u8>>,
    srgb_cache: Option<(Arc<DynamicImage>, bool)>,
    copyright: CopyrightMetadata,
    before_data_url: Option<String>,
}

/// Thread-safe LRU cache (capacity 2) avoiding redundant decode/EXIF/sRGB work during live preview scrubbing.
#[derive(Default)]
pub struct PreviewCache {
    entries: Mutex<VecDeque<CachedSource>>,
}

impl PreviewCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn stat_key(path: &Path) -> Result<(PathBuf, u64, u64), String> {
        let meta = fs::metadata(path)
            .map_err(|e| format!("Failed to stat preview file {}: {e}", path.display()))?;
        let mtime_ns = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
        Ok((path.to_path_buf(), meta.len(), mtime_ns))
    }

    fn get_or_decode(
        &self,
        path: &Path,
        need_full_before_url: bool,
        need_srgb: bool,
    ) -> Result<CachedSource, String> {
        let key = Self::stat_key(path)?;

        {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(pos) = guard.iter().position(|entry| entry.key == key) {
                let mut hit = guard.remove(pos).expect("position valid");
                if need_full_before_url && hit.before_data_url.is_none() {
                    hit.before_data_url = Some(build_before_data_url(
                        &hit.raw_bytes,
                        &hit.oriented,
                        hit.exif_rotated,
                    ));
                }
                if need_srgb && hit.srgb_cache.is_none() {
                    let (norm, converted) = color::normalize_to_srgb(
                        (*hit.oriented).clone(),
                        hit.icc_profile.as_deref(),
                    );
                    hit.srgb_cache = Some((Arc::new(norm), converted));
                }
                let cloned = hit.clone();
                guard.push_front(hit);
                return Ok(cloned);
            }
        }

        let bytes =
            fs::read(path).map_err(|e| format!("Không thể đọc ảnh {}: {e}", path.display()))?;
        let source_fmt = detect_source_format(&bytes, Some(path));
        let exif_ori = read_exif_orientation(&bytes);
        let copyright = read_copyright_metadata(&bytes);
        let (decoded, meta) = color::decode_with_metadata(&bytes)?;
        let (oriented, exif_rotated) =
            apply_exif_and_decoder_orientation(decoded, exif_ori, meta.decoder_orientation);
        let orig_width = oriented.width();
        let orig_height = oriented.height();
        let raw_arc: Arc<[u8]> = Arc::from(bytes.into_boxed_slice());

        let before_data_url = if need_full_before_url {
            Some(build_before_data_url(&raw_arc, &oriented, exif_rotated))
        } else {
            None
        };
        let srgb_cache = if need_srgb {
            let (norm, converted) =
                color::normalize_to_srgb(oriented.clone(), meta.icc_profile.as_deref());
            Some((Arc::new(norm), converted))
        } else {
            None
        };

        let entry = CachedSource {
            key,
            raw_bytes: raw_arc,
            source_fmt,
            orig_width,
            orig_height,
            oriented: Arc::new(oriented),
            exif_rotated,
            icc_profile: meta.icc_profile,
            srgb_cache,
            copyright,
            before_data_url,
        };

        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|existing| existing.key != entry.key);
        guard.push_front(entry.clone());
        while guard.len() > PREVIEW_CACHE_CAP {
            guard.pop_back();
        }
        Ok(entry)
    }
}

fn build_before_data_url(bytes: &[u8], oriented: &DynamicImage, exif_rotated: bool) -> String {
    let web_mime = match image::guess_format(bytes) {
        Ok(ImageFormat::Jpeg) => Some("image/jpeg"),
        Ok(ImageFormat::Png) => Some("image/png"),
        Ok(ImageFormat::WebP) => Some("image/webp"),
        Ok(ImageFormat::Gif) => Some("image/gif"),
        _ => None,
    };
    if !exif_rotated {
        if let Some(mime) = web_mime {
            return bytes_to_data_url(bytes, mime);
        }
    }
    encode_lossless_png_raw(oriented)
        .map(|png| bytes_to_data_url(&png, "image/png"))
        .unwrap_or_default()
}

fn encode_compact_thumb(img: &DynamicImage) -> Result<String, String> {
    let (thumb, _) = resize_with_bounds(
        img.clone(),
        Some(THUMB_MAX_DIM),
        Some(THUMB_MAX_DIM),
        ResizeMode::Fit,
    )?;
    let encoded = encode_webp(&thumb, 84)?;
    Ok(bytes_to_data_url(&encoded, "image/webp"))
}

fn image_to_preview_data_url(path: &Path, apply_exif: bool) -> Result<(String, u32, u32), String> {
    let bytes = fs::read(path)
        .map_err(|e| format!("Failed to read preview image {}: {e}", path.display()))?;

    if svg_opt::is_svg(&bytes, Some(path)) {
        let (w, h) = parse_svg_dimensions(&bytes);
        return Ok((bytes_to_data_url(&bytes, "image/svg+xml"), w, h));
    }

    if avif_dec::is_avif_bytes(&bytes)
        || path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("avif"))
    {
        let decoded = avif_dec::decode_avif_bytes(&bytes)?;
        let w = decoded.width();
        let h = decoded.height();
        let png_bytes = encode_lossless_png_raw(&decoded)?;
        return Ok((bytes_to_data_url(&png_bytes, "image/png"), w, h));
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

/// Runs a pure in-memory sample optimization using an LRU decode cache and optional lightweight
/// thumbnail output (omitting multi-MB full-res Base64 URLs during Settings slider scrubbing).
pub fn build_live_comparison_preview(
    input_path: &Path,
    options: &AppConfig,
    cache: &PreviewCache,
    include_full_images: bool,
) -> Result<LiveComparisonPreview, String> {
    let clean_opts = options.sanitized();
    let raw_head = {
        let meta = fs::metadata(input_path)
            .map_err(|e| format!("Không thể đọc ảnh {}: {e}", input_path.display()))?;
        if meta.len() > 256 * 1024 * 1024 {
            return Err("Sample file exceeds 256 MiB preview safety limit".to_string());
        }
        fs::read(input_path)
            .map_err(|e| format!("Không thể đọc ảnh {}: {e}", input_path.display()))?
    };

    let fmt = detect_source_format(&raw_head, Some(input_path));
    let is_svg_or_gif = fmt == DetectedFormat::Svg
        || (fmt == DetectedFormat::Gif
            && (crate::gif_opt::is_animated_gif(&raw_head)
                || matches!(
                    clean_opts.output_format,
                    crate::config::OutputFormat::Original | crate::config::OutputFormat::Auto
                )));

    if is_svg_or_gif {
        let res = optimize_bytes_in_memory(&raw_head, Some(input_path), &clean_opts)?;
        let (before_width, before_height) = if fmt == DetectedFormat::Svg {
            parse_svg_dimensions(&raw_head)
        } else if let Ok((img, _)) = color::decode_with_metadata(&raw_head) {
            (img.width(), img.height())
        } else {
            (res.width.max(1), res.height.max(1))
        };

        let (before_data_url, after_data_url) = if include_full_images {
            let b_mime = if fmt == DetectedFormat::Svg {
                "image/svg+xml"
            } else {
                "image/gif"
            };
            (
                bytes_to_data_url(&raw_head, b_mime),
                bytes_to_data_url(&res.bytes, &res.mime_type),
            )
        } else {
            (String::new(), String::new())
        };

        let thumb_data_url = if fmt == DetectedFormat::Svg {
            bytes_to_data_url(&res.bytes, "image/svg+xml")
        } else if let Ok((after_img, _)) = color::decode_with_metadata(&res.bytes) {
            encode_compact_thumb(&after_img)
                .unwrap_or_else(|_| bytes_to_data_url(&res.bytes, &res.mime_type))
        } else {
            bytes_to_data_url(&res.bytes, &res.mime_type)
        };

        return Ok(LiveComparisonPreview {
            before_data_url,
            after_data_url,
            thumb_data_url,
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
            target_kb_unmet: res.target_kb_unmet,
            content_type: res.content_type,
        });
    }

    drop(raw_head);
    let cached = cache.get_or_decode(input_path, include_full_images, clean_opts.normalize_srgb)?;
    let (img_for_pipeline, srgb_converted) = if clean_opts.normalize_srgb {
        cached
            .srgb_cache
            .as_ref()
            .map(|(arc_img, conv)| ((**arc_img).clone(), *conv))
            .unwrap_or_else(|| {
                color::normalize_to_srgb((*cached.oriented).clone(), cached.icc_profile.as_deref())
            })
    } else {
        ((*cached.oriented).clone(), false)
    };

    let (res, final_img, _) = run_raster_from_predecoded(
        &cached.raw_bytes,
        cached.source_fmt,
        img_for_pipeline,
        cached.exif_rotated,
        srgb_converted,
        cached.orig_width,
        cached.orig_height,
        Some(&cached.copyright),
        &clean_opts,
        false,
        false,
    )?;

    let thumb_data_url = encode_compact_thumb(&final_img)?;
    let (before_data_url, after_data_url) = if include_full_images {
        let after_url = if res.mime_type == "image/avif" {
            let png = encode_lossless_png_raw(&final_img)?;
            bytes_to_data_url(&png, "image/png")
        } else {
            bytes_to_data_url(&res.bytes, &res.mime_type)
        };
        (cached.before_data_url.unwrap_or_default(), after_url)
    } else {
        (String::new(), String::new())
    };

    Ok(LiveComparisonPreview {
        before_data_url,
        after_data_url,
        thumb_data_url,
        before_width: cached.orig_width,
        before_height: cached.orig_height,
        after_width: res.width,
        after_height: res.height,
        original_size: res.original_size,
        new_size: res.new_size,
        saved_percent: res.saved_percent,
        output_format: res.output_format,
        used_quality: res.used_quality,
        measured_dssim: res.measured_dssim,
        kept_original: res.kept_original,
        target_kb_unmet: res.target_kb_unmet,
        content_type: res.content_type,
    })
}
