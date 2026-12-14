use crate::config::AppConfig;
use crate::processor;
use crate::watermark;
use gif::{ColorOutput, DecodeOptions, DisposalMethod, Encoder, Frame, Repeat};
use image::{DynamicImage, RgbaImage};
use std::borrow::Cow;
use std::io::Cursor;

struct CompositedFrame {
    image: DynamicImage,
    delay: u16,
}

/// Checks quickly whether a byte buffer is an animated GIF (>= 2 frames).
pub fn is_animated_gif(bytes: &[u8]) -> bool {
    let mut opts = DecodeOptions::new();
    opts.set_color_output(ColorOutput::RGBA);
    let Ok(mut decoder) = opts.read_info(Cursor::new(bytes)) else {
        return false;
    };
    let Ok(Some(_)) = decoder.read_next_frame() else {
        return false;
    };
    matches!(decoder.read_next_frame(), Ok(Some(_)))
}

/// Optimizes an animated (or single-frame) GIF while preserving timing, transparency,
/// disposal semantics, optional `max_width` resize, optional watermark, and per-frame delta compression.
pub fn optimize_animated_gif(
    bytes: &[u8],
    options: &AppConfig,
) -> Result<(Vec<u8>, bool, bool), String> {
    let clean = options.sanitized();
    let mut opts = DecodeOptions::new();
    opts.set_color_output(ColorOutput::RGBA);
    let mut decoder = opts
        .read_info(Cursor::new(bytes))
        .map_err(|e| format!("Failed to decode GIF header: {e}"))?;

    let canvas_w = decoder.width() as u32;
    let canvas_h = decoder.height() as u32;
    if canvas_w == 0 || canvas_h == 0 {
        return Err("GIF has zero dimensions".to_string());
    }

    let mut canvas = vec![0u8; (canvas_w * canvas_h * 4) as usize];
    let mut frames: Vec<CompositedFrame> = Vec::new();
    let mut did_resize = false;
    let mut watermark_applied = false;

    while let Some(frame) = decoder
        .read_next_frame()
        .map_err(|e| format!("Failed to read GIF frame: {e}"))?
    {
        let prev_canvas = if frame.dispose == DisposalMethod::Previous {
            Some(canvas.clone())
        } else {
            None
        };

        // Composite current sub-frame onto full RGBA canvas
        let fw = frame.width as u32;
        let fh = frame.height as u32;
        let fx = frame.left as u32;
        let fy = frame.top as u32;
        let src = &frame.buffer;

        for row in 0..fh {
            let cy = fy + row;
            if cy >= canvas_h {
                break;
            }
            for col in 0..fw {
                let cx = fx + col;
                if cx >= canvas_w {
                    break;
                }
                let s_idx = ((row * fw + col) * 4) as usize;
                let c_idx = ((cy * canvas_w + cx) * 4) as usize;
                if s_idx + 3 < src.len() && c_idx + 3 < canvas.len() {
                    let a = src[s_idx + 3];
                    if a > 0 {
                        canvas[c_idx] = src[s_idx];
                        canvas[c_idx + 1] = src[s_idx + 1];
                        canvas[c_idx + 2] = src[s_idx + 2];
                        canvas[c_idx + 3] = a;
                    }
                }
            }
        }

        let rgba = RgbaImage::from_raw(canvas_w, canvas_h, canvas.clone())
            .ok_or_else(|| "Failed to construct GIF canvas frame".to_string())?;
        let mut dyn_frame = DynamicImage::ImageRgba8(rgba);

        if let Some(mw) = clean.max_width {
            if dyn_frame.width() > mw {
                dyn_frame = processor::resize_to_width(&dyn_frame, mw)?;
                did_resize = true;
            }
        }

        let (wm_frame, wm_done) = watermark::apply_watermark(dyn_frame, &clean.watermark)?;
        if wm_done {
            watermark_applied = true;
        }

        let delay = frame.delay.max(2);
        let merged = if let Some(last) = frames.last_mut() {
            if last.image.as_bytes() == wm_frame.as_bytes()
                && last.image.width() == wm_frame.width()
                && last.image.height() == wm_frame.height()
            {
                last.delay = last.delay.saturating_add(delay);
                true
            } else {
                false
            }
        } else {
            false
        };

        if !merged {
            frames.push(CompositedFrame {
                image: wm_frame,
                delay,
            });
        }

        // Apply disposal method for the next frame
        match frame.dispose {
            DisposalMethod::Background => {
                for row in 0..fh {
                    let cy = fy + row;
                    if cy >= canvas_h {
                        break;
                    }
                    for col in 0..fw {
                        let cx = fx + col;
                        if cx >= canvas_w {
                            break;
                        }
                        let c_idx = ((cy * canvas_w + cx) * 4) as usize;
                        if c_idx + 3 < canvas.len() {
                            canvas[c_idx] = 0;
                            canvas[c_idx + 1] = 0;
                            canvas[c_idx + 2] = 0;
                            canvas[c_idx + 3] = 0;
                        }
                    }
                }
            }
            DisposalMethod::Previous => {
                if let Some(prev) = prev_canvas {
                    canvas = prev;
                }
            }
            DisposalMethod::Keep | DisposalMethod::Any => {}
        }
    }

    if frames.is_empty() {
        return Err("GIF contains no frames".to_string());
    }

    let out_w = frames[0].image.width() as u16;
    let out_h = frames[0].image.height() as u16;
    let q = clean.quality.clamp(1, 100);
    let max_colors = ((32.0 + (q as f64 / 100.0) * 223.0).round() as u32).clamp(32, 255);
    let diff_tol: u16 = if q >= 90 { 0 } else if q >= 75 { 4 } else { 10 };

    let mut out = Vec::new();
    {
        let mut encoder = Encoder::new(&mut out, out_w, out_h, &[])
            .map_err(|e| format!("Failed to create GIF encoder: {e}"))?;
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|e| format!("Failed to set GIF repeat: {e}"))?;

        let mut prev_rgba: Option<RgbaImage> = None;

        for (idx, comp_frame) in frames.iter().enumerate() {
            let curr_rgba = comp_frame.image.to_rgba8();

            let (sub_left, sub_top, sub_w, sub_h, sub_pixels, dispose) = if idx == 0 {
                (
                    0u16,
                    0u16,
                    out_w,
                    out_h,
                    curr_rgba.as_raw().clone(),
                    DisposalMethod::Keep,
                )
            } else if let Some(ref prev) = prev_rgba {
                if introduces_transparency(prev, &curr_rgba) {
                    (
                        0u16,
                        0u16,
                        out_w,
                        out_h,
                        curr_rgba.as_raw().clone(),
                        DisposalMethod::Background,
                    )
                } else if let Some((x0, y0, x1, y1)) =
                    dirty_bounding_box(prev, &curr_rgba, diff_tol)
                {
                    let sw = x1 - x0 + 1;
                    let sh = y1 - y0 + 1;
                    let mut delta_buf = Vec::with_capacity((sw * sh * 4) as usize);
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            let cp = curr_rgba.get_pixel(x, y);
                            let pp = prev.get_pixel(x, y);
                            if pixels_similar(cp.0, pp.0, diff_tol) {
                                delta_buf.extend_from_slice(&[0, 0, 0, 0]);
                            } else {
                                delta_buf.extend_from_slice(&cp.0);
                            }
                        }
                    }
                    (
                        x0 as u16,
                        y0 as u16,
                        sw as u16,
                        sh as u16,
                        delta_buf,
                        DisposalMethod::Keep,
                    )
                } else {
                    (0u16, 0u16, 1u16, 1u16, vec![0, 0, 0, 0], DisposalMethod::Keep)
                }
            } else {
                (
                    0u16,
                    0u16,
                    out_w,
                    out_h,
                    curr_rgba.as_raw().clone(),
                    DisposalMethod::Keep,
                )
            };

            let (palette_rgb, indices, trns_idx) =
                quantize_gif_rect(&sub_pixels, sub_w as usize, sub_h as usize, q, max_colors)?;

            let gif_frame = Frame {
                delay: comp_frame.delay,
                dispose,
                transparent: trns_idx,
                needs_user_input: false,
                top: sub_top,
                left: sub_left,
                width: sub_w,
                height: sub_h,
                interlaced: false,
                palette: Some(palette_rgb),
                buffer: Cow::Owned(indices),
            };

            encoder
                .write_frame(&gif_frame)
                .map_err(|e| format!("Failed to write GIF frame {idx}: {e}"))?;

            prev_rgba = Some(curr_rgba);
        }
    }

    Ok((out, did_resize, watermark_applied))
}

fn introduces_transparency(prev: &RgbaImage, curr: &RgbaImage) -> bool {
    prev.pixels()
        .zip(curr.pixels())
        .any(|(p, c)| p[3] >= 128 && c[3] < 128)
}

fn pixels_similar(a: [u8; 4], b: [u8; 4], tol: u16) -> bool {
    if (a[3] < 128) != (b[3] < 128) {
        return false;
    }
    if a[3] < 128 && b[3] < 128 {
        return true;
    }
    a[0].abs_diff(b[0]) as u16 <= tol
        && a[1].abs_diff(b[1]) as u16 <= tol
        && a[2].abs_diff(b[2]) as u16 <= tol
}

fn dirty_bounding_box(
    prev: &RgbaImage,
    curr: &RgbaImage,
    tol: u16,
) -> Option<(u32, u32, u32, u32)> {
    let w = curr.width();
    let h = curr.height();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for y in 0..h {
        for x in 0..w {
            let p = prev.get_pixel(x, y).0;
            let c = curr.get_pixel(x, y).0;
            if !pixels_similar(p, c, tol) {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if found {
        Some((min_x, min_y, max_x, max_y))
    } else {
        None
    }
}

fn quantize_gif_rect(
    rgba_bytes: &[u8],
    width: usize,
    height: usize,
    quality: u8,
    max_colors: u32,
) -> Result<(Vec<u8>, Vec<u8>, Option<u8>), String> {
    let has_transparent = rgba_bytes.chunks_exact(4).any(|px| px[3] < 128);
    let iq_pixels: Vec<imagequant::RGBA> = rgba_bytes
        .chunks_exact(4)
        .map(|px| {
            if px[3] < 128 {
                imagequant::RGBA::new(0, 0, 0, 0)
            } else {
                imagequant::RGBA::new(px[0], px[1], px[2], 255)
            }
        })
        .collect();

    let mut attr = imagequant::new();
    attr.set_max_colors(max_colors.clamp(2, 255))
        .map_err(|e| format!("GIF imagequant max_colors error: {e}"))?;
    attr.set_quality(0, quality.clamp(1, 100))
        .map_err(|e| format!("GIF imagequant quality error: {e}"))?;
    attr.set_speed(4)
        .map_err(|e| format!("GIF imagequant speed error: {e}"))?;

    let mut iq_img = attr
        .new_image(iq_pixels, width, height, 0.0)
        .map_err(|e| format!("GIF imagequant new_image error: {e}"))?;
    let mut res = attr
        .quantize(&mut iq_img)
        .map_err(|e| format!("GIF imagequant quantize error: {e}"))?;
    let _ = res.set_dithering_level(0.75);
    let (mut palette, indices) = res
        .remapped(&mut iq_img)
        .map_err(|e| format!("GIF imagequant remapped error: {e}"))?;

    let trns_idx = if has_transparent {
        palette
            .iter()
            .position(|c| c.a < 128)
            .map(|i| i as u8)
            .or_else(|| {
                if palette.len() < 256 {
                    let idx = palette.len() as u8;
                    palette.push(imagequant::RGBA::new(0, 0, 0, 0));
                    Some(idx)
                } else {
                    None
                }
            })
    } else {
        None
    };

    // GIF palette length must be a power of 2 between 2 and 256 entries
    let target_entries = palette.len().max(2).next_power_of_two().min(256);
    let mut palette_rgb = Vec::with_capacity(target_entries * 3);
    for c in &palette {
        palette_rgb.push(c.r);
        palette_rgb.push(c.g);
        palette_rgb.push(c.b);
    }
    while palette_rgb.len() < target_entries * 3 {
        palette_rgb.push(0);
    }

    Ok((palette_rgb, indices, trns_idx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optimizes_two_frame_animated_gif() {
        let mut raw = Vec::new();
        {
            let palette = [0u8, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];
            let mut enc = Encoder::new(&mut raw, 8, 8, &palette).unwrap();
            enc.set_repeat(Repeat::Infinite).unwrap();
            let f1 = Frame::from_indexed_pixels(8, 8, vec![1u8; 64], None);
            let f2 = Frame::from_indexed_pixels(8, 8, vec![2u8; 64], None);
            enc.write_frame(&f1).unwrap();
            enc.write_frame(&f2).unwrap();
        }
        assert!(is_animated_gif(&raw));
        let cfg = AppConfig::default();
        let (out, resized, wm) = optimize_animated_gif(&raw, &cfg).unwrap();
        assert!(out.starts_with(b"GIF8"));
        assert!(!resized);
        assert!(!wm);
    }
}
