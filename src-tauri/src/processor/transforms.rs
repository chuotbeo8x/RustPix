use crate::config::ResizeMode;
use fast_image_resize::images::Image as FirImage;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::metadata::Orientation;
use image::{DynamicImage, RgbImage, RgbaImage};

/// Rotates/flips decoded pixels according to EXIF Orientation or decoder metadata.
pub(crate) fn apply_exif_and_decoder_orientation(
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

/// Applies explicit user-configured rotation (90/180/270 deg) and horizontal/vertical flips.
pub(crate) fn apply_manual_orientation(
    mut img: DynamicImage,
    rotate_deg: u16,
    flip_h: bool,
    flip_v: bool,
) -> (DynamicImage, bool) {
    let mut changed = false;
    match rotate_deg % 360 {
        90 => {
            img = img.rotate90();
            changed = true;
        }
        180 => {
            img = img.rotate180();
            changed = true;
        }
        270 => {
            img = img.rotate270();
            changed = true;
        }
        _ => {}
    }
    if flip_h {
        img = img.fliph();
        changed = true;
    }
    if flip_v {
        img = img.flipv();
        changed = true;
    }
    (img, changed)
}

/// Resizes an image proportionally to exact `(target_w, target_h)` using SIMD Lanczos3.
pub fn resize_to_exact(
    img: &DynamicImage,
    target_w: u32,
    target_h: u32,
) -> Result<DynamicImage, String> {
    let src_w = img.width();
    let src_h = img.height();
    if target_w == 0
        || target_h == 0
        || src_w == 0
        || src_h == 0
        || (src_w == target_w && src_h == target_h)
    {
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

/// Resizes an image proportionally down to `target_w` width using SIMD Lanczos3.
pub fn resize_to_width(img: &DynamicImage, target_w: u32) -> Result<DynamicImage, String> {
    let src_w = img.width();
    let src_h = img.height();
    if src_w == 0 || src_h == 0 || src_w <= target_w || target_w == 0 {
        return Ok(img.clone());
    }
    let scale = target_w as f64 / src_w as f64;
    let target_h = ((src_h as f64) * scale).round().max(1.0) as u32;
    resize_to_exact(img, target_w, target_h)
}

/// Trims uniform solid or transparent outer borders.
pub fn auto_trim_borders(img: DynamicImage) -> (DynamicImage, bool) {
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
pub fn crop_to_aspect(img: DynamicImage, aspect: Option<&str>) -> (DynamicImage, bool) {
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

/// Computes target downscaled dimensions according to `max_width`, `max_height`, and `ResizeMode`.
pub fn compute_bounded_dimensions(
    src_w: u32,
    src_h: u32,
    max_width: Option<u32>,
    max_height: Option<u32>,
    mode: ResizeMode,
) -> Option<(u32, u32)> {
    if src_w == 0 || src_h == 0 {
        return None;
    }

    let mw = max_width.filter(|&v| v > 0);
    let mh = max_height.filter(|&v| v > 0);

    let scale = match mode {
        ResizeMode::LongestEdge => {
            let max_edge = mw.or(mh)?;
            let longest = src_w.max(src_h);
            if longest <= max_edge {
                return None;
            }
            max_edge as f64 / longest as f64
        }
        ResizeMode::Fit => {
            let sx = mw.map_or(1.0, |w| {
                if src_w > w {
                    w as f64 / src_w as f64
                } else {
                    1.0
                }
            });
            let sy = mh.map_or(1.0, |h| {
                if src_h > h {
                    h as f64 / src_h as f64
                } else {
                    1.0
                }
            });
            let s = sx.min(sy);
            if s >= 1.0 {
                return None;
            }
            s
        }
    };

    let target_w = ((src_w as f64) * scale).round().max(1.0) as u32;
    let target_h = ((src_h as f64) * scale).round().max(1.0) as u32;
    if target_w >= src_w && target_h >= src_h {
        None
    } else {
        Some((target_w, target_h))
    }
}

/// High-speed Lanczos3 SIMD resize down according to `max_width`, `max_height`, and `ResizeMode`.
pub fn resize_with_bounds(
    img: DynamicImage,
    max_width: Option<u32>,
    max_height: Option<u32>,
    mode: ResizeMode,
) -> Result<(DynamicImage, bool), String> {
    let Some((target_w, target_h)) =
        compute_bounded_dimensions(img.width(), img.height(), max_width, max_height, mode)
    else {
        return Ok((img, false));
    };

    let resized = resize_to_exact(&img, target_w, target_h)?;
    Ok((resized, true))
}

pub(crate) fn parse_hex_rgb(hex: &str) -> [u8; 3] {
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
pub(crate) fn to_rgb24_composited(img: &DynamicImage, bg_rgb: [u8; 3]) -> (Vec<u8>, usize, usize) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn manual_orientation_rotates_and_flips() {
        let mut raw = RgbImage::new(2, 3);
        raw.put_pixel(0, 0, Rgb([255, 0, 0]));
        let img = DynamicImage::ImageRgb8(raw);

        let (unchanged, did_none) = apply_manual_orientation(img.clone(), 0, false, false);
        assert!(!did_none);
        assert_eq!((unchanged.width(), unchanged.height()), (2, 3));

        let (rotated, did_rot) = apply_manual_orientation(img.clone(), 90, false, false);
        assert!(did_rot);
        assert_eq!((rotated.width(), rotated.height()), (3, 2));

        let (flipped, did_flip) = apply_manual_orientation(img, 0, true, false);
        assert!(did_flip);
        assert_eq!(flipped.to_rgb8().get_pixel(1, 0), &Rgb([255, 0, 0]));
    }
}
