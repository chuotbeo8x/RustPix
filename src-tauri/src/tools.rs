use crate::color;
use crate::config::{write_bytes_atomic_raw, ResizeMode};
use crate::processor::encoders::{encode_jpeg_mozjpeg, encode_png_quant_oxipng, encode_webp};
use crate::processor::metadata::{parse_svg_dimensions, read_exif_orientation};
use crate::processor::transforms::{
    apply_exif_and_decoder_orientation, parse_hex_rgb, resize_to_exact, resize_with_bounds,
    to_rgb24_composited,
};
use crate::svg_opt;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};
use rgb::FromSlice;
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct StripMetadataResult {
    pub input_path: String,
    pub output_path: String,
    pub format: String,
    pub original_size: u64,
    pub new_size: u64,
    pub saved_bytes: u64,
    pub removed_chunks: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PaletteSwatch {
    pub hex: String,
    pub rgb: String,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub percent: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ColorPaletteResult {
    pub input_path: String,
    pub colors: Vec<PaletteSwatch>,
    pub css_variables: String,
    pub tailwind_snippet: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PdfBundleResult {
    pub output_path: String,
    pub page_count: usize,
    pub file_size: u64,
    pub page_mode: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct WebEmbedResult {
    pub input_path: String,
    pub mime_type: String,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub raw_bytes: usize,
    pub base64_bytes: usize,
    pub data_uri: String,
    pub css_snippet: String,
    pub html_img_snippet: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SocialKitItem {
    pub key: String,
    pub label: String,
    pub filename: String,
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SocialKitResult {
    pub output_dir: String,
    pub items: Vec<SocialKitItem>,
    pub total_size: u64,
    pub meta_tags_snippet: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CollageResult {
    pub output_path: String,
    pub image_count: usize,
    pub columns: u32,
    pub rows: u32,
    pub width: u32,
    pub height: u32,
    pub file_size: u64,
}

pub(crate) fn decode_oriented_srgb(bytes: &[u8]) -> Result<DynamicImage, String> {
    let exif_ori = read_exif_orientation(bytes);
    let (img, decoded_meta) = color::decode_with_metadata(bytes)?;
    let (oriented, _) =
        apply_exif_and_decoder_orientation(img, exif_ori, decoded_meta.decoder_orientation);
    let (srgb, _) = color::normalize_to_srgb(oriented, decoded_meta.icc_profile.as_deref());
    Ok(srgb)
}

fn cover_crop_and_resize(
    img: &DynamicImage,
    target_w: u32,
    target_h: u32,
) -> Result<DynamicImage, String> {
    let sw = img.width().max(1);
    let sh = img.height().max(1);
    let target_ratio = target_w as f64 / target_h as f64;
    let src_ratio = sw as f64 / sh as f64;

    let (crop_w, crop_h) = if (src_ratio - target_ratio).abs() < 0.0005 {
        (sw, sh)
    } else if src_ratio > target_ratio {
        let cw = ((sh as f64) * target_ratio).round().max(1.0) as u32;
        (cw.min(sw), sh)
    } else {
        let ch = ((sw as f64) / target_ratio).round().max(1.0) as u32;
        (sw, ch.min(sh))
    };

    let crop_x = (sw - crop_w) / 2;
    let crop_y = (sh - crop_h) / 2;
    let cropped = if crop_w == sw && crop_h == sh {
        img.clone()
    } else {
        img.crop_imm(crop_x, crop_y, crop_w, crop_h)
    };

    if cropped.width() == target_w && cropped.height() == target_h {
        Ok(cropped)
    } else {
        resize_to_exact(&cropped, target_w, target_h)
    }
}

pub(crate) fn encode_baseline_jpeg_mozjpeg(
    img: &DynamicImage,
    quality: u8,
) -> Result<Vec<u8>, String> {
    let (rgb, w, h) = to_rgb24_composited(img, [255, 255, 255]);
    let q = quality.clamp(1, 100) as f32;

    std::panic::catch_unwind(std::panic::AssertUnwindSafe(
        || -> Result<Vec<u8>, String> {
            let mut comp = mozjpeg::Compress::new(mozjpeg::ColorSpace::JCS_RGB);
            comp.set_size(w, h);
            comp.set_quality(q);
            // PDF /DCTDecode strictly expects baseline sequential JPEG (not progressive)
            comp.set_optimize_coding(true);

            let mut comp = comp
                .start_compress(Vec::new())
                .map_err(|e| format!("MozJPEG baseline start_compress error: {e}"))?;
            comp.write_scanlines(&rgb)
                .map_err(|e| format!("MozJPEG baseline write_scanlines error: {e}"))?;
            comp.finish()
                .map_err(|e| format!("MozJPEG baseline finish error: {e}"))
        },
    ))
    .unwrap_or_else(|_| Err("MozJPEG panicked while encoding baseline JPEG".to_string()))
}

fn encode_by_format_tag(
    img: &DynamicImage,
    format: &str,
    quality: u8,
) -> Result<(Vec<u8>, &'static str, &'static str), String> {
    match format.trim().to_ascii_lowercase().as_str() {
        "jpeg" | "jpg" => {
            let bytes = encode_jpeg_mozjpeg(img, quality, [255, 255, 255], None)?;
            Ok((bytes, "jpg", "image/jpeg"))
        }
        "png" => {
            let bytes = encode_png_quant_oxipng(img, quality, 2, None)?;
            Ok((bytes, "png", "image/png"))
        }
        _ => {
            let bytes = encode_webp(img, quality)?;
            Ok((bytes, "webp", "image/webp"))
        }
    }
}

fn push_unique_label(list: &mut Vec<String>, label: &str) {
    if !list.iter().any(|s| s == label) {
        list.push(label.to_string());
    }
}

/// Losslessly strips EXIF/XMP/IPTC/Comment container metadata from JPEG, PNG, and WebP
/// without decoding or re-encoding image pixel streams.
pub fn strip_jpeg_metadata(bytes: &[u8]) -> Result<(Vec<u8>, Vec<String>), String> {
    if bytes.len() < 2 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err("Not a valid JPEG SOI header".to_string());
    }

    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let mut removed = Vec::new();
    let mut pos = 2usize;

    while pos < bytes.len() {
        if bytes[pos] != 0xFF {
            out.extend_from_slice(&bytes[pos..]);
            break;
        }
        while pos + 1 < bytes.len() && bytes[pos + 1] == 0xFF {
            pos += 1;
        }
        if pos + 1 >= bytes.len() {
            out.extend_from_slice(&bytes[pos..]);
            break;
        }

        let marker = bytes[pos + 1];
        if marker == 0x00 || marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            out.push(0xFF);
            out.push(marker);
            pos += 2;
            continue;
        }
        if marker == 0xD9 {
            out.extend_from_slice(&[0xFF, 0xD9]);
            break;
        }
        if marker == 0xDA {
            out.extend_from_slice(&bytes[pos..]);
            break;
        }

        if pos + 4 > bytes.len() {
            return Err("Truncated JPEG marker segment".to_string());
        }
        let seg_len = u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]) as usize;
        if seg_len < 2 || pos + 2 + seg_len > bytes.len() {
            return Err("Invalid JPEG segment length".to_string());
        }
        let seg_end = pos + 2 + seg_len;

        match marker {
            0xE1 => push_unique_label(&mut removed, "APP1 (EXIF/XMP)"),
            0xEC => push_unique_label(&mut removed, "APP12"),
            0xED => push_unique_label(&mut removed, "APP13 (IPTC)"),
            0xFE => push_unique_label(&mut removed, "COM"),
            _ => {
                out.push(0xFF);
                out.push(marker);
                out.extend_from_slice(&bytes[pos + 2..seg_end]);
            }
        }
        pos = seg_end;
    }

    Ok((out, removed))
}

pub fn strip_png_metadata(bytes: &[u8]) -> Result<(Vec<u8>, Vec<String>), String> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 8 || &bytes[0..8] != PNG_SIG {
        return Err("Not a valid PNG signature".to_string());
    }

    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(PNG_SIG);
    let mut removed = Vec::new();
    let mut pos = 8usize;

    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let chunk_type: [u8; 4] = [
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ];
        let total = len
            .checked_add(12)
            .ok_or_else(|| "PNG chunk size overflow".to_string())?;
        if pos + total > bytes.len() {
            return Err("Truncated PNG chunk".to_string());
        }

        match &chunk_type {
            b"eXIf" => push_unique_label(&mut removed, "eXIf"),
            b"tEXt" => push_unique_label(&mut removed, "tEXt"),
            b"zTXt" => push_unique_label(&mut removed, "zTXt"),
            b"iTXt" => push_unique_label(&mut removed, "iTXt"),
            b"tIME" => push_unique_label(&mut removed, "tIME"),
            _ => out.extend_from_slice(&bytes[pos..pos + total]),
        }

        pos += total;
        if &chunk_type == b"IEND" {
            break;
        }
    }

    Ok((out, removed))
}

pub fn strip_webp_metadata(bytes: &[u8]) -> Result<(Vec<u8>, Vec<String>), String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return Err("Not a valid RIFF/WEBP container".to_string());
    }

    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(b"RIFF\x00\x00\x00\x00WEBP");
    let mut removed = Vec::new();
    let mut pos = 12usize;

    while pos + 8 <= bytes.len() {
        let fourcc = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let data_start = pos + 8;
        let data_end = data_start
            .checked_add(size)
            .ok_or_else(|| "WebP chunk size overflow".to_string())?;
        if data_end > bytes.len() {
            return Err("Truncated WebP RIFF chunk".to_string());
        }
        let next_pos = (data_end + (size & 1)).min(bytes.len());

        if fourcc == b"EXIF" {
            push_unique_label(&mut removed, "EXIF");
        } else if fourcc == b"XMP " {
            push_unique_label(&mut removed, "XMP");
        } else if fourcc == b"VP8X" && size >= 1 {
            out.extend_from_slice(fourcc);
            out.extend_from_slice(&(size as u32).to_le_bytes());
            let mut flags = bytes[data_start];
            // Clear EXIF (bit 3 = 0x08) and XMP (bit 2 = 0x04) metadata flags in VP8X
            flags &= !(0x08 | 0x04);
            out.push(flags);
            out.extend_from_slice(&bytes[data_start + 1..data_end]);
            if size & 1 == 1 {
                out.push(0);
            }
        } else {
            out.extend_from_slice(fourcc);
            out.extend_from_slice(&(size as u32).to_le_bytes());
            out.extend_from_slice(&bytes[data_start..data_end]);
            if size & 1 == 1 {
                out.push(0);
            }
        }

        pos = next_pos;
    }

    let riff_size = (out.len().saturating_sub(8)) as u32;
    out[4..8].copy_from_slice(&riff_size.to_le_bytes());
    Ok((out, removed))
}

pub fn strip_metadata_lossless(
    input_path: &Path,
    output_path: Option<&Path>,
    overwrite: bool,
) -> Result<StripMetadataResult, String> {
    if !input_path.exists() {
        return Err(format!(
            "Input file does not exist: {}",
            input_path.display()
        ));
    }
    let bytes = fs::read(input_path)
        .map_err(|e| format!("Failed to read {}: {e}", input_path.display()))?;
    let original_size = bytes.len() as u64;

    let (format, stripped_bytes, removed_chunks) =
        if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
            let (out, removed) = strip_jpeg_metadata(&bytes)?;
            ("JPEG".to_string(), out, removed)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            let (out, removed) = strip_png_metadata(&bytes)?;
            ("PNG".to_string(), out, removed)
        } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            let (out, removed) = strip_webp_metadata(&bytes)?;
            ("WebP".to_string(), out, removed)
        } else {
            return Err(
                "Lossless metadata strip supports JPEG, PNG, and WebP containers only".to_string(),
            );
        };

    let target = if let Some(out) = output_path {
        out.to_path_buf()
    } else if overwrite {
        input_path.to_path_buf()
    } else {
        let parent = input_path.parent().unwrap_or_else(|| Path::new("."));
        let stem = input_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("image");
        let ext = input_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin");
        parent.join(format!("{stem}_clean.{ext}"))
    };

    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
        }
    }

    let final_bytes = if removed_chunks.is_empty() && target == input_path {
        bytes
    } else {
        write_bytes_atomic_raw(&target, &stripped_bytes)?;
        stripped_bytes
    };

    let new_size = final_bytes.len() as u64;
    let saved_bytes = original_size.saturating_sub(new_size);

    Ok(StripMetadataResult {
        input_path: input_path.to_string_lossy().to_string(),
        output_path: target.to_string_lossy().to_string(),
        format,
        original_size,
        new_size,
        saved_bytes,
        removed_chunks,
    })
}

pub fn extract_color_palette(
    input_path: &Path,
    max_colors: u8,
) -> Result<ColorPaletteResult, String> {
    if !input_path.exists() {
        return Err(format!(
            "Input file does not exist: {}",
            input_path.display()
        ));
    }
    let bytes = fs::read(input_path)
        .map_err(|e| format!("Failed to read {}: {e}", input_path.display()))?;
    if svg_opt::is_svg(&bytes, Some(input_path)) {
        return Err(
            "Palette extraction requires a raster image (PNG, JPEG, WebP, etc.)".to_string(),
        );
    }

    let decoded = decode_oriented_srgb(&bytes)?;
    let (small, _) = resize_with_bounds(decoded, Some(256), Some(256), ResizeMode::Fit)?;
    let rgba = small.to_rgba8();
    let w = rgba.width() as usize;
    let h = rgba.height() as usize;

    let target_colors = u32::from(max_colors.clamp(3, 12));
    let mut attr = imagequant::new();
    attr.set_max_colors(target_colors)
        .map_err(|e| format!("ImageQuant set_max_colors error: {e}"))?;
    attr.set_speed(3)
        .map_err(|e| format!("ImageQuant set_speed error: {e}"))?;

    let mut iq_img = attr
        .new_image_borrowed(rgba.as_raw().as_rgba(), w, h, 0.0)
        .map_err(|e| format!("ImageQuant borrow error: {e}"))?;
    let mut res = attr
        .quantize(&mut iq_img)
        .map_err(|e| format!("ImageQuant quantize error: {e}"))?;
    let _ = res.set_dithering_level(0.0);
    let (palette, indices) = res
        .remapped(&mut iq_img)
        .map_err(|e| format!("ImageQuant remap error: {e}"))?;

    let mut opaque_counts = vec![0u64; palette.len()];
    let mut all_counts = vec![0u64; palette.len()];
    let mut opaque_total = 0u64;
    let mut all_total = 0u64;

    for &idx in &indices {
        let i = idx as usize;
        if let Some(color) = palette.get(i) {
            all_counts[i] += 1;
            all_total += 1;
            if color.a >= 128 {
                opaque_counts[i] += 1;
                opaque_total += 1;
            }
        }
    }

    let (counts, denom) = if opaque_total > 0 {
        (&opaque_counts, opaque_total)
    } else {
        (&all_counts, all_total.max(1))
    };

    let mut entries: Vec<(usize, u64)> = counts
        .iter()
        .enumerate()
        .filter(|(_, &cnt)| cnt > 0)
        .map(|(idx, &cnt)| (idx, cnt))
        .collect();
    entries.sort_by_key(|a| std::cmp::Reverse(a.1));

    let colors: Vec<PaletteSwatch> = entries
        .into_iter()
        .take(target_colors as usize)
        .map(|(idx, cnt)| {
            let c = palette[idx];
            let pct = ((cnt as f64 / denom as f64) * 1000.0).round() / 10.0;
            PaletteSwatch {
                hex: format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b),
                rgb: format!("rgb({}, {}, {})", c.r, c.g, c.b),
                r: c.r,
                g: c.g,
                b: c.b,
                percent: pct,
            }
        })
        .collect();

    let mut css_lines = vec![":root {".to_string()];
    let mut tw_lines = vec!["colors: {".to_string()];
    for (idx, sw) in colors.iter().enumerate() {
        let num = idx + 1;
        css_lines.push(format!("  --palette-{num}: {};", sw.hex));
        tw_lines.push(format!("  'brand-{num}': '{}',", sw.hex));
    }
    css_lines.push("}".to_string());
    tw_lines.push("}".to_string());

    Ok(ColorPaletteResult {
        input_path: input_path.to_string_lossy().to_string(),
        colors,
        css_variables: css_lines.join("\n"),
        tailwind_snippet: tw_lines.join("\n"),
    })
}

/// Lengths are in points (1/72 inch).
pub(crate) struct PdfPage {
    pub width: f64,
    pub height: f64,
    pub images: Vec<PdfImage>,
}

/// One JPEG on a page, measured from the bottom left corner of the page.
pub(crate) struct PdfImage {
    pub jpeg_bytes: Vec<u8>,
    pub px_w: u32,
    pub px_h: u32,
    pub draw_w: f64,
    pub draw_h: f64,
    pub draw_x: f64,
    pub draw_y: f64,
}

/// Assembles a PDF 1.4 file.
pub(crate) fn build_pdf(pages: &[PdfPage]) -> Vec<u8> {
    // Object 1 is the catalog and 2 the page list. Then, for every page: the page itself, its
    // drawing commands, and its images.
    let mut next_obj = 3;
    let page_objs: Vec<usize> = pages
        .iter()
        .map(|page| {
            let obj = next_obj;
            next_obj += 2 + page.images.len();
            obj
        })
        .collect();
    let total_objects = next_obj - 1;
    let mut offsets: Vec<usize> = vec![0; total_objects + 1];

    let mut pdf = Vec::with_capacity(64 * 1024);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    offsets[1] = pdf.len();
    let _ = write!(pdf, "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    let kids: Vec<String> = page_objs.iter().map(|obj| format!("{obj} 0 R")).collect();
    offsets[2] = pdf.len();
    let _ = write!(
        pdf,
        "2 0 obj\n<< /Type /Pages /Kids [{}] /Count {} >>\nendobj\n",
        kids.join(" "),
        pages.len()
    );

    for (page, &page_obj) in pages.iter().zip(&page_objs) {
        let cont_obj = page_obj + 1;
        let first_img_obj = page_obj + 2;
        let mut names = String::new();
        let mut content_stream = String::new();
        for (i, img) in page.images.iter().enumerate() {
            names.push_str(&format!("/Im{i} {} 0 R ", first_img_obj + i));
            content_stream.push_str(&format!(
                "q\n{:.2} 0 0 {:.2} {:.2} {:.2} cm\n/Im{i} Do\nQ\n",
                img.draw_w, img.draw_h, img.draw_x, img.draw_y
            ));
        }

        offsets[page_obj] = pdf.len();
        let _ = write!(
            pdf,
            "{page_obj} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /XObject << {names}>> >> /Contents {cont_obj} 0 R >>\nendobj\n",
            page.width, page.height
        );

        offsets[cont_obj] = pdf.len();
        let _ = write!(
            pdf,
            "{cont_obj} 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            content_stream.len(),
            content_stream
        );

        for (i, img) in page.images.iter().enumerate() {
            let img_obj = first_img_obj + i;
            offsets[img_obj] = pdf.len();
            let _ = write!(
                pdf,
                "{img_obj} 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
                img.px_w,
                img.px_h,
                img.jpeg_bytes.len()
            );
            pdf.extend_from_slice(&img.jpeg_bytes);
            pdf.extend_from_slice(b"\nendstream\nendobj\n");
        }
    }

    let xref_offset = pdf.len();
    let _ = write!(pdf, "xref\n0 {}\n", total_objects + 1);
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        let _ = writeln!(pdf, "{off:010} 00000 n ");
    }
    let _ = write!(
        pdf,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        total_objects + 1,
        xref_offset
    );
    pdf
}

pub fn images_to_pdf(
    input_paths: &[PathBuf],
    output_path: &Path,
    page_mode: &str,
    quality: u8,
) -> Result<PdfBundleResult, String> {
    if input_paths.is_empty() {
        return Err("Select at least one image to build a PDF".to_string());
    }

    let is_a4 = page_mode.trim().eq_ignore_ascii_case("a4");
    let mode_label = if is_a4 { "a4" } else { "auto" }.to_string();

    let mut pages = Vec::with_capacity(input_paths.len());
    for path in input_paths {
        if !path.exists() {
            return Err(format!("Image does not exist: {}", path.display()));
        }
        let raw = fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        let img = decode_oriented_srgb(&raw)?;
        let (px_w, px_h) = img.dimensions();
        let jpeg_bytes = encode_baseline_jpeg_mozjpeg(&img, quality)?;

        let img_pt_w = (px_w as f64 * 0.75).max(1.0);
        let img_pt_h = (px_h as f64 * 0.75).max(1.0);

        let (page_w, page_h, draw_w, draw_h, draw_x, draw_y) = if is_a4 {
            let pw = 595.28_f64;
            let ph = 841.89_f64;
            let margin = 24.0_f64;
            let avail_w = pw - margin * 2.0;
            let avail_h = ph - margin * 2.0;
            let scale = (avail_w / img_pt_w).min(avail_h / img_pt_h);
            let dw = img_pt_w * scale;
            let dh = img_pt_h * scale;
            let dx = (pw - dw) * 0.5;
            let dy = (ph - dh) * 0.5;
            (pw, ph, dw, dh, dx, dy)
        } else {
            (img_pt_w, img_pt_h, img_pt_w, img_pt_h, 0.0, 0.0)
        };

        pages.push(PdfPage {
            width: page_w,
            height: page_h,
            images: vec![PdfImage {
                jpeg_bytes,
                px_w,
                px_h,
                draw_w,
                draw_h,
                draw_x,
                draw_y,
            }],
        });
    }

    let page_count = pages.len();
    let pdf = build_pdf(&pages);

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
        }
    }
    write_bytes_atomic_raw(output_path, &pdf)?;

    Ok(PdfBundleResult {
        output_path: output_path.to_string_lossy().to_string(),
        page_count,
        file_size: pdf.len() as u64,
        page_mode: mode_label,
    })
}

pub fn generate_web_embed(
    input_path: &Path,
    format: &str,
    quality: u8,
    max_width: Option<u32>,
) -> Result<WebEmbedResult, String> {
    if !input_path.exists() {
        return Err(format!(
            "Input file does not exist: {}",
            input_path.display()
        ));
    }
    let raw = fs::read(input_path)
        .map_err(|e| format!("Failed to read {}: {e}", input_path.display()))?;
    let is_svg_input = svg_opt::is_svg(&raw, Some(input_path));
    let requested_fmt = format.trim().to_ascii_lowercase();

    let (encoded, fmt_label, mime_type, width, height) =
        if is_svg_input && (requested_fmt == "original" || requested_fmt == "svg") {
            let optimized = svg_opt::optimize_svg(&raw, quality, false)?;
            let (w, h) = parse_svg_dimensions(&optimized);
            (
                optimized,
                "SVG".to_string(),
                "image/svg+xml".to_string(),
                w,
                h,
            )
        } else if is_svg_input {
            return Err("SVG inputs only support SVG / Original inline embed".to_string());
        } else {
            let img = decode_oriented_srgb(&raw)?;
            let (resized, _) =
                resize_with_bounds(img, max_width.filter(|&w| w > 0), None, ResizeMode::Fit)?;
            let resolved_fmt = if requested_fmt == "original" {
                match input_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
                    .as_deref()
                {
                    Some("jpg") | Some("jpeg") => "jpeg",
                    Some("png") => "png",
                    _ => "webp",
                }
            } else {
                requested_fmt.as_str()
            };
            let (bytes, ext, mime) = encode_by_format_tag(&resized, resolved_fmt, quality)?;
            (
                bytes,
                ext.to_ascii_uppercase(),
                mime.to_string(),
                resized.width(),
                resized.height(),
            )
        };

    let b64 = BASE64_STANDARD.encode(&encoded);
    let data_uri = format!("data:{mime_type};base64,{b64}");
    let css_snippet = format!(
        ".bg-embed {{\n  background-image: url(\"{data_uri}\");\n  background-size: cover;\n  background-position: center;\n}}"
    );
    let html_img_snippet = format!(
        "<img src=\"{data_uri}\" width=\"{width}\" height=\"{height}\" alt=\"\" decoding=\"async\" loading=\"lazy\" />"
    );

    Ok(WebEmbedResult {
        input_path: input_path.to_string_lossy().to_string(),
        mime_type,
        format: fmt_label,
        width,
        height,
        raw_bytes: encoded.len(),
        base64_bytes: b64.len(),
        data_uri,
        css_snippet,
        html_img_snippet,
    })
}

pub fn generate_social_kit(
    input_path: &Path,
    output_dir: Option<&Path>,
    format: &str,
    quality: u8,
) -> Result<SocialKitResult, String> {
    if !input_path.exists() {
        return Err(format!(
            "Input file does not exist: {}",
            input_path.display()
        ));
    }
    let raw = fs::read(input_path)
        .map_err(|e| format!("Failed to read {}: {e}", input_path.display()))?;
    if svg_opt::is_svg(&raw, Some(input_path)) {
        return Err(
            "Social Kit generator requires a raster image (PNG, JPEG, WebP, etc.)".to_string(),
        );
    }
    let decoded = decode_oriented_srgb(&raw)?;

    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("social");
    let target_dir = if let Some(dir) = output_dir {
        dir.to_path_buf()
    } else {
        let parent = input_path.parent().unwrap_or_else(|| Path::new("."));
        parent.join(format!("{stem}-social-kit"))
    };
    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("Failed to create directory {}: {e}", target_dir.display()))?;

    let specs: [(&str, &str, u32, u32); 4] = [
        ("og", "Open Graph / LinkedIn", 1200, 630),
        ("ig-square", "Instagram Square", 1080, 1080),
        ("story", "Reels / Story / TikTok", 1080, 1920),
        ("yt-thumb", "YouTube Thumbnail", 1280, 720),
    ];

    let mut items = Vec::with_capacity(specs.len());
    let mut total_size = 0u64;
    let mut chosen_ext = "webp";

    for (key, label, w, h) in specs {
        let resized = cover_crop_and_resize(&decoded, w, h)?;
        let (bytes, ext, _) = encode_by_format_tag(&resized, format, quality)?;
        chosen_ext = ext;
        let filename = format!("{stem}-{key}-{w}x{h}.{ext}");
        let out_path = target_dir.join(&filename);
        write_bytes_atomic_raw(&out_path, &bytes)?;
        let size = bytes.len() as u64;
        total_size += size;
        items.push(SocialKitItem {
            key: key.to_string(),
            label: label.to_string(),
            filename,
            path: out_path.to_string_lossy().to_string(),
            width: w,
            height: h,
            size,
        });
    }

    let og_name = items
        .first()
        .map(|i| i.filename.as_str())
        .unwrap_or("og-1200x630.webp");
    let meta_tags_snippet = format!(
        "<meta property=\"og:image\" content=\"/assets/{og_name}\" />\n\
         <meta property=\"og:image:width\" content=\"1200\" />\n\
         <meta property=\"og:image:height\" content=\"630\" />\n\
         <meta name=\"twitter:card\" content=\"summary_large_image\" />\n\
         <meta name=\"twitter:image\" content=\"/assets/{og_name}\" />\n\
         <!-- Variants exported in *.{chosen_ext} -->"
    );

    Ok(SocialKitResult {
        output_dir: target_dir.to_string_lossy().to_string(),
        items,
        total_size,
        meta_tags_snippet,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn create_image_collage(
    input_paths: &[PathBuf],
    output_path: &Path,
    layout: &str,
    columns: u32,
    gap_px: u32,
    bg_color: &str,
    cell_size: u32,
    format: &str,
    quality: u8,
) -> Result<CollageResult, String> {
    if input_paths.is_empty() {
        return Err("Select at least 1 image for collage".to_string());
    }
    if input_paths.len() > 36 {
        return Err("Collage supports up to 36 images at once".to_string());
    }

    let count = input_paths.len() as u32;
    let gap = gap_px.clamp(0, 64);
    let cell = cell_size.clamp(120, 1600);
    let bg = parse_hex_rgb(bg_color);

    let (cols, rows) = match layout.trim().to_ascii_lowercase().as_str() {
        "horizontal" | "row" => (count, 1),
        "vertical" | "col" | "column" => (1, count),
        _ => {
            let c = columns.clamp(1, count.min(8));
            let r = count.div_ceil(c);
            (c, r)
        }
    };

    let canvas_w = cols
        .saturating_mul(cell)
        .saturating_add((cols + 1).saturating_mul(gap));
    let canvas_h = rows
        .saturating_mul(cell)
        .saturating_add((rows + 1).saturating_mul(gap));
    if canvas_w == 0 || canvas_h == 0 || canvas_w > 16384 || canvas_h > 16384 {
        return Err(format!(
            "Collage canvas {canvas_w}x{canvas_h} exceeds safe 16384px limit; reduce cell size or count"
        ));
    }

    let mut canvas = RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([bg[0], bg[1], bg[2], 255]));

    for (idx, path) in input_paths.iter().enumerate() {
        if !path.exists() {
            return Err(format!("Image does not exist: {}", path.display()));
        }
        let raw = fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        let decoded = decode_oriented_srgb(&raw)?;
        let tile = cover_crop_and_resize(&decoded, cell, cell)?.to_rgba8();

        let i = idx as u32;
        let col = i % cols;
        let row = i / cols;
        let x = (gap + col * (cell + gap)) as i64;
        let y = (gap + row * (cell + gap)) as i64;
        image::imageops::overlay(&mut canvas, &tile, x, y);
    }

    let composite = DynamicImage::ImageRgba8(canvas);
    let (encoded, _, _) = encode_by_format_tag(&composite, format, quality)?;

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
        }
    }
    write_bytes_atomic_raw(output_path, &encoded)?;

    Ok(CollageResult {
        output_path: output_path.to_string_lossy().to_string(),
        image_count: input_paths.len(),
        columns: cols,
        rows,
        width: canvas_w,
        height: canvas_h,
        file_size: encoded.len() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn strip_png_removes_text_and_exif_keeps_pixels() {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        let ihdr_data = [0u8; 13];
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(13u32.to_be_bytes()));
        ihdr.extend_from_slice(b"IHDR");
        ihdr.extend_from_slice(&ihdr_data);
        ihdr.extend_from_slice(&[0u8; 4]);
        raw.extend_from_slice(&ihdr);

        let text_payload = b"Comment\0secret";
        raw.extend_from_slice(&(text_payload.len() as u32).to_be_bytes());
        raw.extend_from_slice(b"tEXt");
        raw.extend_from_slice(text_payload);
        raw.extend_from_slice(&[0u8; 4]);

        raw.extend_from_slice(&0u32.to_be_bytes());
        raw.extend_from_slice(b"IEND");
        raw.extend_from_slice(&[0u8; 4]);

        let (stripped, removed) = strip_png_metadata(&raw).unwrap();
        assert_eq!(removed, vec!["tEXt".to_string()]);
        assert!(stripped.len() < raw.len());
    }

    #[test]
    fn baseline_pdf_builder_produces_valid_pdf_header_and_eof() {
        let dir = std::env::temp_dir().join(format!(
            "rustpix_pdf_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let img_path = dir.join("sample.png");
        let pdf_path = dir.join("out.pdf");

        let mut rgb = image::RgbImage::new(16, 16);
        for p in rgb.pixels_mut() {
            *p = Rgb([234, 88, 12]);
        }
        DynamicImage::ImageRgb8(rgb).save(&img_path).unwrap();

        let res = images_to_pdf(&[img_path], &pdf_path, "a4", 85).unwrap();
        assert_eq!(res.page_count, 1);
        let pdf_bytes = fs::read(&pdf_path).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        assert!(pdf_bytes.ends_with(b"%%EOF\n"));
        assert!(String::from_utf8_lossy(&pdf_bytes).contains("/DCTDecode"));

        let _ = fs::remove_dir_all(&dir);
    }
}
