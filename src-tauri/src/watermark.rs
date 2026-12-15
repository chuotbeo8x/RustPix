use crate::color;
use crate::config::{WatermarkConfig, WatermarkMode, WatermarkPosition};
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use fast_image_resize::images::Image as FirImage;
use fast_image_resize::images::ImageRef as FirImageRef;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::{DynamicImage, RgbImage, Rgba, RgbaImage};
use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::UNIX_EPOCH;

static SYSTEM_FONT_BYTES: OnceLock<Option<Vec<u8>>> = OnceLock::new();

#[derive(Clone)]
struct CachedLogo {
    key: (String, u64, u64),
    rgba: Arc<RgbaImage>,
}

static LOGO_CACHE: OnceLock<Mutex<VecDeque<CachedLogo>>> = OnceLock::new();

fn load_cached_logo(path: &Path) -> Result<Arc<RgbaImage>, String> {
    let meta = fs::metadata(path)
        .map_err(|e| format!("Watermark image metadata error {}: {e}", path.display()))?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX));
    let key = (path.to_string_lossy().into_owned(), meta.len(), mtime_ns);

    let cache = LOGO_CACHE.get_or_init(|| Mutex::new(VecDeque::with_capacity(4)));
    {
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = guard.iter().position(|entry| entry.key == key) {
            let hit = guard.remove(pos).expect("position valid");
            let cloned = Arc::clone(&hit.rgba);
            guard.push_front(hit);
            return Ok(cloned);
        }
    }

    let bytes = fs::read(path)
        .map_err(|e| format!("Failed to read watermark image {}: {e}", path.display()))?;
    let (decoded, _) = color::decode_with_metadata(&bytes)?;
    let rgba = Arc::new(decoded.to_rgba8());

    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    guard.retain(|entry| entry.key != key);
    guard.push_front(CachedLogo {
        key,
        rgba: Arc::clone(&rgba),
    });
    while guard.len() > 4 {
        guard.pop_back();
    }
    Ok(rgba)
}

fn load_system_font() -> Option<&'static [u8]> {
    SYSTEM_FONT_BYTES
        .get_or_init(|| {
            let candidates = [
                r"C:\Windows\Fonts\segoeui.ttf",
                r"C:\Windows\Fonts\arial.ttf",
                r"C:\Windows\Fonts\calibri.ttf",
                r"C:\Windows\Fonts\tahoma.ttf",
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/System/Library/Fonts/Helvetica.ttc",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            ];
            for path in candidates {
                if let Ok(bytes) = fs::read(path) {
                    if FontRef::try_from_slice(&bytes).is_ok() {
                        return Some(bytes);
                    }
                }
            }
            None
        })
        .as_deref()
}

/// Applies text or image watermark onto `img` using Porter-Duff alpha compositing.
pub fn apply_watermark(
    img: DynamicImage,
    cfg: &WatermarkConfig,
) -> Result<(DynamicImage, bool), String> {
    if !cfg.enabled {
        return Ok((img, false));
    }

    let img_w = img.width();
    let img_h = img.height();
    if img_w < 16 || img_h < 16 {
        return Ok((img, false));
    }

    let clean = cfg.sanitized();
    let target_w = ((img_w as f64) * (clean.scale_percent as f64 / 100.0))
        .round()
        .max(24.0) as u32;

    let stamp_opt = match clean.mode {
        WatermarkMode::Image => build_image_stamp(clean.image_path.as_deref(), target_w)?,
        WatermarkMode::Text => build_text_stamp(&clean.text, target_w)?,
    };

    let Some(stamp) = stamp_opt else {
        return Ok((img, false));
    };

    let had_alpha = img.color().has_alpha();
    let mut canvas = img.to_rgba8();
    let opacity_factor = clean.opacity as f32 / 100.0;

    let stamp_w = stamp.width() as i32;
    let stamp_h = stamp.height() as i32;
    let cw = canvas.width() as i32;
    let ch = canvas.height() as i32;
    let margin = clean.margin_px as i32;

    match clean.position {
        WatermarkPosition::Tile => {
            let step_x = (stamp_w + margin.max(stamp_w / 2)).max(24);
            let step_y = (stamp_h + margin.max(stamp_h)).max(24);
            let mut row = 0i32;
            let mut y = margin;
            while y < ch {
                let stagger = if row % 2 == 1 { step_x / 2 } else { 0 };
                let mut x = margin - stagger;
                while x < cw {
                    composite_stamp(&mut canvas, &stamp, x, y, opacity_factor);
                    x += step_x;
                }
                y += step_y;
                row += 1;
            }
        }
        pos => {
            let (x, y) = match pos {
                WatermarkPosition::TopLeft => (margin, margin),
                WatermarkPosition::TopRight => ((cw - stamp_w - margin).max(0), margin),
                WatermarkPosition::BottomLeft => (margin, (ch - stamp_h - margin).max(0)),
                WatermarkPosition::BottomRight => (
                    (cw - stamp_w - margin).max(0),
                    (ch - stamp_h - margin).max(0),
                ),
                WatermarkPosition::Center => ((cw - stamp_w) / 2, (ch - stamp_h) / 2),
                WatermarkPosition::Tile => (0, 0),
            };
            composite_stamp(&mut canvas, &stamp, x, y, opacity_factor);
        }
    }

    if had_alpha {
        Ok((DynamicImage::ImageRgba8(canvas), true))
    } else {
        let mut rgb_raw = Vec::with_capacity((img_w * img_h * 3) as usize);
        for px in canvas.pixels() {
            rgb_raw.push(px[0]);
            rgb_raw.push(px[1]);
            rgb_raw.push(px[2]);
        }
        let rgb = RgbImage::from_raw(img_w, img_h, rgb_raw)
            .ok_or_else(|| "Failed to rebuild RGB image after watermark".to_string())?;
        Ok((DynamicImage::ImageRgb8(rgb), true))
    }
}

fn build_image_stamp(path_opt: Option<&str>, target_w: u32) -> Result<Option<RgbaImage>, String> {
    let Some(path_str) = path_opt.filter(|s| !s.trim().is_empty()) else {
        return Ok(None);
    };
    let path = Path::new(path_str);
    if !path.exists() {
        return Err(format!("Watermark image not found: {}", path.display()));
    }

    let wm_img = load_cached_logo(path)?;
    let src_w = wm_img.width();
    let src_h = wm_img.height();
    if src_w == 0 || src_h == 0 {
        return Ok(None);
    }

    let dst_w = target_w.max(1);
    let dst_h = ((src_h as f64) * (dst_w as f64 / src_w as f64))
        .round()
        .max(1.0) as u32;

    if src_w == dst_w && src_h == dst_h {
        return Ok(Some((*wm_img).clone()));
    }

    let src_fir = FirImageRef::new(src_w, src_h, wm_img.as_raw(), PixelType::U8x4)
        .map_err(|e| format!("Watermark resize buffer error: {e}"))?;
    let mut dst_fir = FirImage::new(dst_w, dst_h, PixelType::U8x4);
    let opts = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3))
        .use_alpha(true);
    let mut resizer = Resizer::new();
    resizer
        .resize(&src_fir, &mut dst_fir, Some(&opts))
        .map_err(|e| format!("Watermark resize error: {e}"))?;

    let resized = RgbaImage::from_raw(dst_w, dst_h, dst_fir.into_vec())
        .ok_or_else(|| "Failed to build resized watermark stamp".to_string())?;
    Ok(Some(resized))
}

fn build_text_stamp(text: &str, target_w: u32) -> Result<Option<RgbaImage>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    if let Some(font_bytes) = load_system_font() {
        if let Ok(font) = FontRef::try_from_slice(font_bytes) {
            return Ok(Some(render_ttf_text_stamp(&font, trimmed, target_w)));
        }
    }

    Ok(Some(render_bitmap_fallback_stamp(trimmed, target_w)))
}

fn render_ttf_text_stamp(font: &FontRef<'_>, text: &str, target_w: u32) -> RgbaImage {
    // Measure at a reference font size of 64px, then scale proportionally to target_w
    let ref_px = 64.0f32;
    let ref_scaled = font.as_scaled(PxScale::from(ref_px));
    let mut ref_advance = 0.0f32;
    let mut prev_gid = None;
    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(p) = prev_gid {
            ref_advance += ref_scaled.kern(p, gid);
        }
        ref_advance += ref_scaled.h_advance(gid);
        prev_gid = Some(gid);
    }

    let font_px = if ref_advance > 1.0 {
        (ref_px * (target_w as f32 / ref_advance)).clamp(12.0, 2000.0)
    } else {
        24.0
    };

    let scale = PxScale::from(font_px);
    let scaled = font.as_scaled(scale);
    let pad = (font_px * 0.25).ceil().max(4.0) as i32;

    let mut total_w = 0.0f32;
    let mut prev = None;
    let mut glyphs = Vec::new();
    let baseline = pad as f32 + scaled.ascent();

    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(p) = prev {
            total_w += scaled.kern(p, gid);
        }
        let g = gid.with_scale_and_position(scale, point(pad as f32 + total_w, baseline));
        total_w += scaled.h_advance(gid);
        glyphs.push(g);
        prev = Some(gid);
    }

    let canvas_w = (total_w.ceil() as i32 + pad * 2).max(16) as u32;
    let line_h = (scaled.ascent() - scaled.descent()).ceil().max(12.0) as i32;
    let canvas_h = (line_h + pad * 2).max(16) as u32;

    let mut img = RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([0, 0, 0, 0]));
    let shadow_offset = (font_px * 0.05).round().max(1.0) as i32;

    // Pass 1: subtle dark drop shadow for legibility on bright backgrounds
    for g in &glyphs {
        if let Some(outlined) = font.outline_glyph(g.clone()) {
            let bounds = outlined.px_bounds();
            outlined.draw(|dx, dy, cov| {
                let x = bounds.min.x as i32 + dx as i32 + shadow_offset;
                let y = bounds.min.y as i32 + dy as i32 + shadow_offset;
                if x >= 0 && y >= 0 && (x as u32) < canvas_w && (y as u32) < canvas_h {
                    let a = (cov * 190.0).round().clamp(0.0, 255.0) as u8;
                    blend_pixel(&mut img, x as u32, y as u32, [0, 0, 0, a]);
                }
            });
        }
    }

    // Pass 2: crisp white foreground text
    for g in glyphs {
        if let Some(outlined) = font.outline_glyph(g) {
            let bounds = outlined.px_bounds();
            outlined.draw(|dx, dy, cov| {
                let x = bounds.min.x as i32 + dx as i32;
                let y = bounds.min.y as i32 + dy as i32;
                if x >= 0 && y >= 0 && (x as u32) < canvas_w && (y as u32) < canvas_h {
                    let a = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
                    blend_pixel(&mut img, x as u32, y as u32, [255, 255, 255, a]);
                }
            });
        }
    }

    img
}

/// Minimal built-in 5x7 ASCII glyph fallback when no system TTF font is available.
fn render_bitmap_fallback_stamp(text: &str, target_w: u32) -> RgbaImage {
    let chars: Vec<char> = text.chars().collect();
    let char_count = chars.len().max(1) as u32;
    let raw_w = char_count * 6;
    let scale = (target_w / raw_w).max(1);
    let w = (raw_w * scale + 8).max(24);
    let h = (7 * scale + 8).max(16);
    let mut img = RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 0]));

    for (idx, ch) in chars.iter().enumerate() {
        let bits = glyph_5x7(*ch);
        let ox = 4 + (idx as u32) * 6 * scale;
        let oy = 4;
        for (row, &mask) in bits.iter().enumerate() {
            for col in 0..5 {
                if (mask >> (4 - col)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = ox + col * scale + sx;
                            let py = oy + (row as u32) * scale + sy;
                            if px + 1 < w && py + 1 < h {
                                blend_pixel(&mut img, px + 1, py + 1, [0, 0, 0, 170]);
                            }
                            if px < w && py < h {
                                blend_pixel(&mut img, px, py, [255, 255, 255, 255]);
                            }
                        }
                    }
                }
            }
        }
    }

    img
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10011, 0b10101, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '©' => [
            0b01110, 0b10001, 0b10111, 0b10100, 0b10111, 0b10001, 0b01110,
        ],
        ' ' => [0; 7],
        _ => [
            0b00000, 0b00000, 0b00100, 0b00000, 0b00100, 0b00000, 0b00000,
        ],
    }
}

fn composite_stamp(
    canvas: &mut RgbaImage,
    stamp: &RgbaImage,
    dst_x: i32,
    dst_y: i32,
    opacity_factor: f32,
) {
    let cw = canvas.width() as i32;
    let ch = canvas.height() as i32;
    let sw = stamp.width() as i32;
    let sh = stamp.height() as i32;

    for sy in 0..sh {
        let ty = dst_y + sy;
        if ty < 0 || ty >= ch {
            continue;
        }
        for sx in 0..sw {
            let tx = dst_x + sx;
            if tx < 0 || tx >= cw {
                continue;
            }
            let sp = stamp.get_pixel(sx as u32, sy as u32);
            if sp[3] == 0 {
                continue;
            }
            let effective_a = ((sp[3] as f32) * opacity_factor).round().clamp(0.0, 255.0) as u8;
            if effective_a > 0 {
                blend_pixel(
                    canvas,
                    tx as u32,
                    ty as u32,
                    [sp[0], sp[1], sp[2], effective_a],
                );
            }
        }
    }
}

fn blend_pixel(canvas: &mut RgbaImage, x: u32, y: u32, src: [u8; 4]) {
    let sa = src[3] as f32 / 255.0;
    if sa <= 0.0 {
        return;
    }
    let dst = canvas.get_pixel_mut(x, y);
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        *dst = Rgba([0, 0, 0, 0]);
        return;
    }

    let blend_c = |sc: u8, dc: u8| -> u8 {
        let val = (sc as f32 * sa + dc as f32 * da * (1.0 - sa)) / out_a;
        val.round().clamp(0.0, 255.0) as u8
    };

    dst[0] = blend_c(src[0], dst[0]);
    dst[1] = blend_c(src[1], dst[1]);
    dst[2] = blend_c(src[2], dst[2]);
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_watermark_renders_without_error() {
        let base = DynamicImage::ImageRgb8(RgbImage::from_pixel(128, 96, image::Rgb([30, 40, 50])));
        let cfg = WatermarkConfig {
            enabled: true,
            mode: WatermarkMode::Text,
            text: "RUSTPIX".to_string(),
            ..Default::default()
        };
        let (out, applied) = apply_watermark(base, &cfg).unwrap();
        assert!(applied);
        assert_eq!(out.width(), 128);
        assert_eq!(out.height(), 96);
    }
}
