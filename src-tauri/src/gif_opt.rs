use crate::config::AppConfig;
use crate::processor::transforms;
use crate::watermark;
use gif::{ColorOutput, DecodeOptions, DisposalMethod, Encoder, Frame, MemoryLimit};
use image::{DynamicImage, RgbaImage};
use rgb::FromSlice;
use std::borrow::Cow;
use std::io::Cursor;
use std::num::NonZeroU64;

const MAX_GIF_FRAMES: usize = 2_000;
const MAX_GIF_DIM: u32 = 8_192;
const MAX_GIF_MEMORY_BYTES: usize = 512 * 1024 * 1024;
const GIF_DECODER_MEM_LIMIT: u64 = 64 * 1024 * 1024;

struct DecodedCanvasFrame {
    rgba: RgbaImage,
    delay: u16,
}

#[derive(Debug, Clone)]
pub struct GifOptimizeOutput {
    pub bytes: Vec<u8>,
    pub resized: bool,
    pub cropped: bool,
    pub trimmed: bool,
    pub watermark_applied: bool,
    pub orig_width: u32,
    pub orig_height: u32,
    pub width: u32,
    pub height: u32,
}

/// Checks quickly whether a byte buffer is an animated GIF (>= 2 frames).
pub fn is_animated_gif(bytes: &[u8]) -> bool {
    let mut opts = DecodeOptions::new();
    opts.set_color_output(ColorOutput::RGBA);
    if let Some(lim) = NonZeroU64::new(GIF_DECODER_MEM_LIMIT) {
        opts.set_memory_limit(MemoryLimit::Bytes(lim));
    }
    let Ok(mut decoder) = opts.read_info(Cursor::new(bytes)) else {
        return false;
    };
    let Ok(Some(_)) = decoder.read_next_frame() else {
        return false;
    };
    matches!(decoder.read_next_frame(), Ok(Some(_)))
}

/// Optimizes an animated (or single-frame) GIF while enforcing decode limits, preserving loop repeat
/// and delays, preventing disposal ghosting via look-ahead clearing, supporting trim/crop/max_width/max_height/resize_mode,
/// optional watermark, and per-frame delta compression.
pub fn optimize_animated_gif(
    bytes: &[u8],
    options: &AppConfig,
) -> Result<GifOptimizeOutput, String> {
    let clean = options.sanitized();
    let mut opts = DecodeOptions::new();
    opts.set_color_output(ColorOutput::RGBA);
    if let Some(lim) = NonZeroU64::new(GIF_DECODER_MEM_LIMIT) {
        opts.set_memory_limit(MemoryLimit::Bytes(lim));
    }
    let mut decoder = opts
        .read_info(Cursor::new(bytes))
        .map_err(|e| format!("Failed to decode GIF header: {e}"))?;

    let repeat_mode = decoder.repeat();
    let canvas_w = decoder.width() as u32;
    let canvas_h = decoder.height() as u32;
    if canvas_w == 0 || canvas_h == 0 {
        return Err("GIF has zero dimensions".to_string());
    }
    if canvas_w > MAX_GIF_DIM || canvas_h > MAX_GIF_DIM {
        return Err(format!(
            "GIF dimensions {canvas_w}x{canvas_h} exceed limit of {MAX_GIF_DIM}px"
        ));
    }
    let frame_byte_size = (canvas_w as usize)
        .checked_mul(canvas_h as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "GIF canvas size overflow".to_string())?;
    if frame_byte_size > MAX_GIF_MEMORY_BYTES {
        return Err("GIF frame allocation exceeds safety memory limit".to_string());
    }

    let mut canvas = vec![0u8; frame_byte_size];
    let mut raw_frames: Vec<DecodedCanvasFrame> = Vec::new();
    let mut total_alloc_bytes = frame_byte_size;

    while let Some(frame) = decoder
        .read_next_frame()
        .map_err(|e| format!("Failed to read GIF frame: {e}"))?
    {
        if raw_frames.len() >= MAX_GIF_FRAMES {
            return Err(format!(
                "GIF exceeds maximum supported frames ({MAX_GIF_FRAMES})"
            ));
        }
        total_alloc_bytes = total_alloc_bytes
            .checked_add(frame_byte_size)
            .ok_or_else(|| "GIF total memory limit exceeded".to_string())?;
        if total_alloc_bytes > MAX_GIF_MEMORY_BYTES {
            return Err("GIF total decoded frames exceed 512 MiB memory limit".to_string());
        }

        let prev_canvas = if frame.dispose == DisposalMethod::Previous {
            Some(canvas.clone())
        } else {
            None
        };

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

        // Respect browser default (delay 0 -> 100ms), preserve valid delays >= 2cs without bloating
        let delay = if frame.delay == 0 {
            10
        } else {
            frame.delay.max(2)
        };
        let merged = if let Some(last) = raw_frames.last_mut() {
            if last.rgba.as_raw() == rgba.as_raw() {
                last.delay = last.delay.saturating_add(delay);
                true
            } else {
                false
            }
        } else {
            false
        };

        if !merged {
            raw_frames.push(DecodedCanvasFrame { rgba, delay });
        }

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

    if raw_frames.is_empty() {
        return Err("GIF contains no frames".to_string());
    }

    // Compute union bounding box across all frames if auto_trim is enabled so every frame keeps identical dimensions
    let trim_rect = if clean.auto_trim {
        compute_union_trim_rect(&raw_frames, canvas_w, canvas_h)
    } else {
        None
    };
    let did_trim = trim_rect.is_some();

    let mut transformed_frames: Vec<(RgbaImage, u16)> = Vec::with_capacity(raw_frames.len());
    let mut did_crop = false;
    let mut did_resize = false;
    let mut watermark_applied = false;

    for raw_frame in raw_frames {
        let mut dyn_frame = DynamicImage::ImageRgba8(raw_frame.rgba);
        if let Some((tx, ty, tw, th)) = trim_rect {
            dyn_frame = dyn_frame.crop_imm(tx, ty, tw, th);
        }
        let (cropped, frame_cropped) =
            transforms::crop_to_aspect(dyn_frame, clean.crop_aspect.as_deref());
        if frame_cropped {
            did_crop = true;
        }
        let (bounded, frame_resized) = transforms::resize_with_bounds(
            cropped,
            clean.max_width,
            clean.max_height,
            clean.resize_mode,
        )?;
        if frame_resized {
            did_resize = true;
        }
        let (wm_frame, wm_done) = watermark::apply_watermark(bounded, &clean.watermark)?;
        if wm_done {
            watermark_applied = true;
        }
        transformed_frames.push((wm_frame.to_rgba8(), raw_frame.delay));
    }

    let out_w_u32 = transformed_frames[0].0.width();
    let out_h_u32 = transformed_frames[0].0.height();
    let out_w = u16::try_from(out_w_u32)
        .map_err(|_| format!("GIF output width {out_w_u32} exceeds 16-bit GIF limit"))?;
    let out_h = u16::try_from(out_h_u32)
        .map_err(|_| format!("GIF output height {out_h_u32} exceeds 16-bit GIF limit"))?;

    let q = clean.quality.clamp(1, 100);
    let max_colors = ((32.0 + (q as f64 / 100.0) * 223.0).round() as u32).clamp(32, 255);
    let diff_tol: u16 = if q >= 90 {
        0
    } else if q >= 75 {
        4
    } else {
        10
    };

    let mut out = Vec::new();
    {
        let mut encoder = Encoder::new(&mut out, out_w, out_h, &[])
            .map_err(|e| format!("Failed to create GIF encoder: {e}"))?;
        encoder
            .set_repeat(repeat_mode)
            .map_err(|e| format!("Failed to set GIF repeat: {e}"))?;

        let mut prev_rgba: Option<&RgbaImage> = None;
        let mut prev_cleared = false;

        for idx in 0..transformed_frames.len() {
            let (ref curr_rgba, delay) = transformed_frames[idx];

            // Look ahead 1 frame: if the *next* frame needs newly transparent pixels, THIS frame must clear
            // the full canvas with DisposalMethod::Background before frame `idx + 1` renders.
            let next_needs_clear = transformed_frames
                .get(idx + 1)
                .is_some_and(|(next_rgba, _)| introduces_transparency(curr_rgba, next_rgba));

            let (sub_left, sub_top, sub_w, sub_h, sub_pixels): (u16, u16, u16, u16, Cow<'_, [u8]>) =
                if idx == 0 || prev_cleared || next_needs_clear {
                    (0, 0, out_w, out_h, Cow::Borrowed(curr_rgba.as_raw()))
                } else if let Some(prev) = prev_rgba {
                    if let Some((x0, y0, x1, y1)) = dirty_bounding_box(prev, curr_rgba, diff_tol) {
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
                            Cow::Owned(delta_buf),
                        )
                    } else {
                        (0, 0, 1, 1, Cow::Owned(vec![0, 0, 0, 0]))
                    }
                } else {
                    (0, 0, out_w, out_h, Cow::Borrowed(curr_rgba.as_raw()))
                };

            let dispose = if next_needs_clear {
                DisposalMethod::Background
            } else {
                DisposalMethod::Keep
            };

            let (palette_rgb, indices, trns_idx) = quantize_gif_rect(
                sub_pixels.as_ref(),
                sub_w as usize,
                sub_h as usize,
                q,
                max_colors,
            )?;

            let gif_frame = Frame {
                delay,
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

            prev_cleared = next_needs_clear;
            prev_rgba = Some(curr_rgba);
        }
    }

    Ok(GifOptimizeOutput {
        bytes: out,
        resized: did_resize,
        cropped: did_crop,
        trimmed: did_trim,
        watermark_applied,
        orig_width: canvas_w,
        orig_height: canvas_h,
        width: out_w_u32,
        height: out_h_u32,
    })
}

fn compute_union_trim_rect(
    frames: &[DecodedCanvasFrame],
    w: u32,
    h: u32,
) -> Option<(u32, u32, u32, u32)> {
    if w < 4 || h < 4 || frames.is_empty() {
        return None;
    }
    let corner = frames[0].rgba.get_pixel(0, 0).0;
    let trim_transparent = corner[3] <= 8;
    let is_bg = |px: [u8; 4]| -> bool {
        if trim_transparent || px[3] <= 8 {
            px[3] <= 8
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
    let mut found = false;

    for f in frames {
        for y in 0..h {
            for x in 0..w {
                if !is_bg(f.rgba.get_pixel(x, y).0) {
                    found = true;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
    }
    if !found {
        return None;
    }
    let cw = max_x - min_x + 1;
    let ch = max_y - min_y + 1;
    if cw == w && ch == h {
        None
    } else {
        Some((min_x, min_y, cw, ch))
    }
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

type QuantizedGifFrame = (Vec<u8>, Vec<u8>, Option<u8>);

fn quantize_gif_rect(
    rgba_bytes: &[u8],
    width: usize,
    height: usize,
    quality: u8,
    max_colors: u32,
) -> Result<QuantizedGifFrame, String> {
    let has_transparent = rgba_bytes.as_chunks::<4>().0.iter().any(|px| px[3] < 128);
    let normalized_buf: Vec<u8>;
    let slice_rgba = if has_transparent {
        normalized_buf = rgba_bytes
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|px| {
                if px[3] < 128 {
                    [0, 0, 0, 0]
                } else {
                    [px[0], px[1], px[2], 255]
                }
            })
            .collect();
        normalized_buf.as_slice()
    } else {
        rgba_bytes
    };

    let mut attr = imagequant::new();
    attr.set_max_colors(max_colors.clamp(2, 255))
        .map_err(|e| format!("GIF imagequant max_colors error: {e}"))?;
    attr.set_quality(0, quality.clamp(1, 100))
        .map_err(|e| format!("GIF imagequant quality error: {e}"))?;
    attr.set_speed(4)
        .map_err(|e| format!("GIF imagequant speed error: {e}"))?;

    let mut iq_img = attr
        .new_image_borrowed(slice_rgba.as_rgba(), width, height, 0.0)
        .map_err(|e| format!("GIF imagequant new_image_borrowed error: {e}"))?;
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
    use crate::config::ResizeMode;
    use gif::Repeat;

    #[test]
    fn optimizes_two_frame_animated_gif_preserving_repeat_and_dims() {
        let mut raw = Vec::new();
        {
            let palette = [0u8, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];
            let mut enc = Encoder::new(&mut raw, 12, 8, &palette).unwrap();
            enc.set_repeat(Repeat::Finite(3)).unwrap();
            let mut f1 = Frame::from_indexed_pixels(12, 8, vec![1u8; 96], None);
            f1.delay = 5;
            let mut f2 = Frame::from_indexed_pixels(12, 8, vec![2u8; 96], None);
            f2.delay = 7;
            enc.write_frame(&f1).unwrap();
            enc.write_frame(&f2).unwrap();
        }
        assert!(is_animated_gif(&raw));
        let cfg = AppConfig::default();
        let out = optimize_animated_gif(&raw, &cfg).unwrap();
        assert!(out.bytes.starts_with(b"GIF8"));
        assert!(!out.resized);
        assert!(!out.watermark_applied);
        assert_eq!((out.width, out.height), (12, 8));

        let opts = DecodeOptions::new();
        let mut dec = opts.read_info(Cursor::new(&out.bytes)).unwrap();
        assert_eq!(dec.repeat(), Repeat::Finite(3));
        assert_eq!(dec.read_next_frame().unwrap().unwrap().delay, 5);
    }

    #[test]
    fn transparency_clearance_avoids_ghosting_on_prior_frame() {
        // Frame 1: solid red 8x8; Frame 2: top half transparent, bottom half blue
        let mut raw = Vec::new();
        {
            let palette = [0u8, 0, 0, 200, 0, 0, 0, 0, 200];
            let mut enc = Encoder::new(&mut raw, 8, 8, &palette).unwrap();
            enc.set_repeat(Repeat::Infinite).unwrap();

            let mut f1 = Frame::from_indexed_pixels(8, 8, vec![1u8; 64], None);
            f1.dispose = DisposalMethod::Background;
            f1.delay = 4;

            let mut p2 = vec![0u8; 64];
            for px in p2[32..].iter_mut() {
                *px = 2;
            }
            let mut f2 = Frame::from_indexed_pixels(8, 8, p2, Some(0));
            f2.delay = 4;

            enc.write_frame(&f1).unwrap();
            enc.write_frame(&f2).unwrap();
        }
        let cfg = AppConfig::default();
        let out = optimize_animated_gif(&raw, &cfg).unwrap();

        let mut opts = DecodeOptions::new();
        opts.set_color_output(ColorOutput::RGBA);
        let mut dec = opts.read_info(Cursor::new(&out.bytes)).unwrap();
        let out_f1_dispose = dec.read_next_frame().unwrap().unwrap().dispose;
        assert_eq!(out_f1_dispose, DisposalMethod::Background);
        let out_f2 = dec.read_next_frame().unwrap().unwrap();
        // Top row of frame 2 must be transparent, not red ghost
        assert_eq!(out_f2.buffer[3], 0);
    }

    #[test]
    fn gif_respects_max_height_and_crop_aspect() {
        let mut raw = Vec::new();
        {
            let palette = [0u8, 0, 0, 255, 0, 0];
            let mut enc = Encoder::new(&mut raw, 40, 20, &palette).unwrap();
            let f1 = Frame::from_indexed_pixels(40, 20, vec![1u8; 800], None);
            enc.write_frame(&f1).unwrap();
        }
        let cfg = AppConfig {
            crop_aspect: Some("1:1".to_string()),
            max_height: Some(10),
            resize_mode: ResizeMode::Fit,
            ..Default::default()
        };

        let out = optimize_animated_gif(&raw, &cfg).unwrap();
        assert!(out.cropped);
        assert!(out.resized);
        assert_eq!((out.width, out.height), (10, 10));
    }
}
