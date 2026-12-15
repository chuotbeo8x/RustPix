use dssim_core::{Dssim, DssimImage, ToRGBAPLU};
use image::{DynamicImage, GenericImageView, Limits, RgbaImage};
use imgref::Img;
use rgb::FromSlice;
use std::collections::HashSet;
use std::io::Cursor;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageContentType {
    Photo,
    Graphic,
}

impl ImageContentType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Photo => "photo",
            Self::Graphic => "graphic",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ContentAnalysis {
    pub content_type: ImageContentType,
    #[allow(dead_code)]
    pub unique_colors_15bit: usize,
    #[allow(dead_code)]
    pub flat_ratio: f64,
    #[allow(dead_code)]
    pub has_transparency: bool,
}

#[derive(Debug, Clone)]
pub struct DssimSearchResult {
    pub bytes: Vec<u8>,
    pub chosen_quality: u8,
    pub measured_dssim: f64,
}

/// Automatically classifies an image as either `Photo` (natural gradients, high color count)
/// or `Graphic` (UI, logos, text, flat areas, transparency, limited palette).
/// Uses `GenericImageView::get_pixel` directly without allocating a temporary RGBA8 buffer.
pub fn classify_image_content(img: &DynamicImage) -> ContentAnalysis {
    let w = img.width();
    let h = img.height();

    if w == 0 || h == 0 {
        return ContentAnalysis {
            content_type: ImageContentType::Photo,
            unique_colors_15bit: 0,
            flat_ratio: 0.0,
            has_transparency: false,
        };
    }

    let step_x = (w / 256).max(1);
    let step_y = (h / 256).max(1);
    let has_alpha_channel = img.color().has_alpha();

    let mut colors_15bit = HashSet::with_capacity(4096);
    let mut total_samples: usize = 0;
    let mut transparent_samples: usize = 0;
    let mut adjacent_pairs: usize = 0;
    let mut flat_pairs: usize = 0;

    let mut prev_row: Vec<[u8; 3]> = Vec::new();

    for y in (0..h).step_by(step_y as usize) {
        let mut current_row: Vec<[u8; 3]> = Vec::new();
        let mut prev_px: Option<[u8; 3]> = None;

        for (col_idx, x) in (0..w).step_by(step_x as usize).enumerate() {
            let px = img.get_pixel(x, y).0;
            total_samples += 1;

            if has_alpha_channel && px[3] < 250 {
                transparent_samples += 1;
            }

            let rgb = [px[0], px[1], px[2]];
            let bucket = (((px[0] as u16) >> 3) << 10)
                | (((px[1] as u16) >> 3) << 5)
                | ((px[2] as u16) >> 3);
            colors_15bit.insert(bucket);

            if let Some(left) = prev_px {
                adjacent_pairs += 1;
                let diff = rgb[0].abs_diff(left[0]) as u16
                    + rgb[1].abs_diff(left[1]) as u16
                    + rgb[2].abs_diff(left[2]) as u16;
                if diff <= 3 {
                    flat_pairs += 1;
                }
            }

            if let Some(top) = prev_row.get(col_idx) {
                adjacent_pairs += 1;
                let diff = rgb[0].abs_diff(top[0]) as u16
                    + rgb[1].abs_diff(top[1]) as u16
                    + rgb[2].abs_diff(top[2]) as u16;
                if diff <= 3 {
                    flat_pairs += 1;
                }
            }

            prev_px = Some(rgb);
            current_row.push(rgb);
        }

        prev_row = current_row;
    }

    let unique_colors_15bit = colors_15bit.len();
    let flat_ratio = if adjacent_pairs > 0 {
        flat_pairs as f64 / adjacent_pairs as f64
    } else {
        0.0
    };
    let has_transparency =
        has_alpha_channel && total_samples > 0 && (transparent_samples * 200 > total_samples);

    let is_graphic = has_transparency
        || unique_colors_15bit <= 256
        || (flat_ratio >= 0.62 && unique_colors_15bit <= 2500)
        || (unique_colors_15bit <= 900 && flat_ratio >= 0.45);

    ContentAnalysis {
        content_type: if is_graphic {
            ImageContentType::Graphic
        } else {
            ImageContentType::Photo
        },
        unique_colors_15bit,
        flat_ratio,
        has_transparency,
    }
}

/// Composites an image containing transparency onto an opaque `bg_rgb` backdrop so DSSIM comparisons
/// against alpha-stripping codecs (like JPEG) reflect the real flattened image rather than transparent black.
pub fn composite_alpha_on_bg(img: &DynamicImage, bg_rgb: [u8; 3]) -> DynamicImage {
    if !img.color().has_alpha() {
        return img.clone();
    }
    let w = img.width();
    let h = img.height();
    let rgba = img.to_rgba8();
    let mut out = RgbaImage::new(w, h);
    for (src, dst) in rgba.pixels().zip(out.pixels_mut()) {
        let a = src[3] as u16;
        let inv = 255 - a;
        dst[0] = ((src[0] as u16 * a + bg_rgb[0] as u16 * inv) / 255) as u8;
        dst[1] = ((src[1] as u16 * a + bg_rgb[1] as u16 * inv) / 255) as u8;
        dst[2] = ((src[2] as u16 * a + bg_rgb[2] as u16 * inv) / 255) as u8;
        dst[3] = 255;
    }
    DynamicImage::ImageRgba8(out)
}

fn to_dssim_image(attr: &Dssim, img: &DynamicImage) -> Option<DssimImage<f32>> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w < 8 || h < 8 {
        return None;
    }

    let plu = if let Some(rgba) = img.as_rgba8() {
        rgba.as_raw().as_rgba().to_rgbaplu()
    } else {
        let owned_rgba = img.to_rgba8();
        owned_rgba.as_raw().as_rgba().to_rgbaplu()
    };
    let img_ref = Img::new(plu, w, h);
    attr.create_image(&img_ref)
}

fn decode_candidate_bounded(bytes: &[u8]) -> Result<DynamicImage, String> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(32_768);
    limits.max_image_height = Some(32_768);
    limits.max_alloc = Some(512 * 1024 * 1024);

    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("Failed to inspect DSSIM candidate format: {e}"))?;
    reader.limits(limits);
    reader
        .decode()
        .map_err(|e| format!("Failed to decode DSSIM candidate: {e}"))
}

/// Uses binary search over quality `[min_q..=max_q]` to find the lowest encoder quality
/// whose perceptual DSSIM distance against `reference` stays at or below `target_dssim`.
pub fn find_optimal_quality_dssim<F>(
    reference: &DynamicImage,
    target_dssim: f64,
    min_q: u8,
    max_q: u8,
    encode_fn: F,
) -> Result<DssimSearchResult, String>
where
    F: Fn(u8) -> Result<Vec<u8>, String>,
{
    let attr = Dssim::new();
    let mut lo = min_q.clamp(10, 95);
    let mut hi = max_q.clamp(lo, 100);

    let mut ref_dssim_alpha = to_dssim_image(&attr, reference);
    if ref_dssim_alpha.is_none() {
        let bytes = encode_fn(hi)?;
        return Ok(DssimSearchResult {
            bytes,
            chosen_quality: hi,
            measured_dssim: 0.0,
        });
    }
    let mut ref_dssim_composited: Option<DssimImage<f32>> = None;

    let mut best_meeting_target: Option<DssimSearchResult> = None;
    let mut best_fallback: Option<DssimSearchResult> = None;

    for _ in 0..7 {
        if lo > hi {
            break;
        }
        let mid = lo + (hi - lo) / 2;
        let cand_bytes = encode_fn(mid)?;
        let cand_img = decode_candidate_bounded(&cand_bytes)
            .map_err(|e| format!("DSSIM quality {mid}: {e}"))?;

        let active_ref = if reference.color().has_alpha() && !cand_img.color().has_alpha() {
            if ref_dssim_composited.is_none() {
                let comp = composite_alpha_on_bg(reference, [255, 255, 255]);
                ref_dssim_composited = to_dssim_image(&attr, &comp);
            }
            ref_dssim_composited.as_ref().or(ref_dssim_alpha.as_ref())
        } else {
            ref_dssim_alpha.as_ref()
        };

        let score = match (active_ref, to_dssim_image(&attr, &cand_img)) {
            (Some(r), Some(cand_dssim)) => {
                let (val, _) = attr.compare(r, &cand_dssim);
                f64::from(val)
            }
            _ => 0.0,
        };

        let candidate = DssimSearchResult {
            bytes: cand_bytes,
            chosen_quality: mid,
            measured_dssim: score,
        };

        let is_better_fallback = best_fallback
            .as_ref()
            .is_none_or(|b| score < b.measured_dssim);
        if is_better_fallback {
            best_fallback = Some(candidate.clone());
        }

        if score <= target_dssim {
            best_meeting_target = Some(candidate);
            if mid == lo {
                break;
            }
            hi = mid - 1;
        } else {
            if mid == hi {
                break;
            }
            lo = mid + 1;
        }
    }

    drop(ref_dssim_alpha.take());
    drop(ref_dssim_composited.take());

    best_meeting_target
        .or(best_fallback)
        .ok_or_else(|| "DSSIM search did not produce a valid encoded candidate".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{RgbImage, RgbaImage};

    #[test]
    fn classifies_flat_transparent_as_graphic_and_gradient_as_photo() {
        let mut graphic = RgbaImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let px = if x < 32 {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 0, 0]
                };
                graphic.put_pixel(x, y, image::Rgba(px));
            }
        }
        let g_analysis = classify_image_content(&DynamicImage::ImageRgba8(graphic));
        assert_eq!(g_analysis.content_type, ImageContentType::Graphic);

        let mut photo = RgbImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                photo.put_pixel(
                    x,
                    y,
                    image::Rgb([(x * 4) as u8, (y * 4) as u8, ((x * 7 + y * 5) % 255) as u8]),
                );
            }
        }
        let p_analysis = classify_image_content(&DynamicImage::ImageRgb8(photo));
        assert_eq!(p_analysis.content_type, ImageContentType::Photo);
    }

    #[test]
    fn composite_alpha_on_bg_matches_flattened_jpeg_reference() {
        let mut img = RgbaImage::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                let px = if x < 16 {
                    [200, 100, 50, 255]
                } else {
                    [0, 0, 0, 0]
                };
                img.put_pixel(x, y, image::Rgba(px));
            }
        }
        let dyn_alpha = DynamicImage::ImageRgba8(img);
        let flattened = composite_alpha_on_bg(&dyn_alpha, [255, 255, 255]).to_rgba8();
        assert_eq!(flattened.get_pixel(24, 16).0, [255, 255, 255, 255]);
        assert_eq!(flattened.get_pixel(4, 16).0, [200, 100, 50, 255]);
    }
}
