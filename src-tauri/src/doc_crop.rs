//! "Crop documents" tool: flattens the sheet of paper or card inside four corners of a photo.
//! The UI finds the corners; everything that touches the pixels of the result happens here, at the
//! full resolution of the photo.

use crate::processor::encoders::{encode_jpeg_mozjpeg, encode_png_quant_oxipng};
use crate::processor::paths::write_new_file;
use crate::processor::transforms::{
    apply_manual_orientation, resize_to_exact, to_rgb24_composited,
};
use crate::processor::{bytes_to_data_url, collect_scanned_images, ScannedImageItem};
use crate::tools::{
    build_pdf, decode_oriented_srgb, encode_baseline_jpeg_mozjpeg, PdfImage, PdfPage,
};
use image::{DynamicImage, RgbImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

const OUTPUT_DIR_NAME: &str = "RustPix_Crop";
/// Long side of the copy that is shown on screen and searched for documents.
const VIEW_SIZE: u32 = 1600;
const PREVIEW_SIZE: u32 = 1000;
const CACHED_VIEWS: usize = 3;
/// A strongly tilted sheet is stretched back to its real shape. These keep that within reason.
const MAX_CROP_SIDE: f64 = 16_000.0;
const MAX_CROP_PIXELS: f64 = 80_000_000.0;
const WHITE: [f32; 3] = [255.0; 3];
const A4_POINTS: (f64, f64) = (595.28, 841.89);
/// CCCD, driving licence and bank card: 85.6 x 53.98 mm.
const CARD_POINTS: (f64, f64) = (153.01, 242.65);
/// Most printers cannot print closer to the edge than this.
const SHEET_MARGIN: f64 = 24.0;
const CARD_GAP: f64 = 24.0;

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Corner {
    pub x: f64,
    pub y: f64,
}

/// One document in one photo.
#[derive(Debug, Clone, Deserialize)]
pub struct DocCrop {
    pub input_path: String,
    /// Top-left, top-right, bottom-right, bottom-left, as fractions of the photo.
    pub corners: [Corner; 4],
    /// Width divided by height of the real document, before `turn`.
    pub aspect: f64,
    /// Clockwise turn of the result: 0, 90, 180 or 270.
    pub turn: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DocColor {
    #[default]
    Original,
    Gray,
    /// Black ink on white paper, judged against the light around each pixel.
    Bw,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct DocLook {
    pub color: DocColor,
    /// 0 (unchanged) to 100.
    pub brightness: u8,
    pub contrast: u8,
    pub sharpen: bool,
    pub denoise: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DocFormat {
    Jpg,
    Png,
    Pdf,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DocExportOptions {
    pub format: DocFormat,
    pub quality: u8,
    /// Longest side of the result in pixels; `None` keeps every pixel of the photo.
    pub max_side: Option<u32>,
    /// PDF only: put everything on A4 sheets, with cards in their real size sharing a sheet.
    #[serde(default)]
    pub a4_sheets: bool,
    pub output_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocSource {
    pub width: u32,
    pub height: u32,
    pub view_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocSavedFile {
    pub path: String,
    pub width: u32,
    pub height: u32,
    pub size: u64,
}

/// Photos in the given files and folders. Vector and animated files are left out.
pub fn scan_images(paths: &[String]) -> Vec<ScannedImageItem> {
    let mut found: Vec<ScannedImageItem> = collect_scanned_images(paths, None)
        .into_iter()
        .filter(|item| {
            let path = Path::new(&item.input_path);
            let is_photo = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| !e.eq_ignore_ascii_case("svg") && !e.eq_ignore_ascii_case("gif"));
            // A file picked by itself is always welcome; our own results in a folder are not.
            let own_result = item.source_root.is_some()
                && path
                    .components()
                    .any(|c| c.as_os_str().eq_ignore_ascii_case(OUTPUT_DIR_NAME));
            is_photo && !own_result
        })
        .collect();
    // Folders are read in no fixed order, but the list becomes the page order of a joined PDF.
    for folder in
        found.chunk_by_mut(|a, b| a.source_root.is_some() && a.source_root == b.source_root)
    {
        folder.sort_by_cached_key(|item| item.input_path.to_lowercase());
    }
    found
}

#[derive(Clone, PartialEq)]
struct ViewKey {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
}

impl ViewKey {
    fn read(path: &Path) -> Result<Self, String> {
        let meta =
            fs::metadata(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Ok(Self {
            path: path.to_path_buf(),
            size: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

/// Small copies of the photos opened last, so that dragging a corner does not decode the photo again.
#[derive(Default)]
pub struct DocCache {
    views: Mutex<VecDeque<(ViewKey, Arc<RgbImage>)>>,
}

impl DocCache {
    pub fn load(&self, path: &Path) -> Result<DocSource, String> {
        let key = ViewKey::read(path)?;
        let photo = open_photo(path)?;
        let (width, height) = photo.dimensions();
        let view = Arc::new(shrink_to(photo, Some(VIEW_SIZE))?);
        let jpeg = encode_view(&view, 90)?;
        self.remember(key, view);
        Ok(DocSource {
            width,
            height,
            view_url: bytes_to_data_url(&jpeg, "image/jpeg"),
        })
    }

    pub fn preview(&self, crop: &DocCrop, look: &DocLook) -> Result<String, String> {
        let path = PathBuf::from(&crop.input_path);
        let view = self.view(&path)?;
        let flat = shrink_to(flatten(&view, crop)?, Some(PREVIEW_SIZE))?;
        let jpeg = encode_view(&apply_look(flat, look), 88)?;
        Ok(bytes_to_data_url(&jpeg, "image/jpeg"))
    }

    fn view(&self, path: &Path) -> Result<Arc<RgbImage>, String> {
        let key = ViewKey::read(path)?;
        {
            let views = self.views.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, view)) = views.iter().find(|(k, _)| *k == key) {
                return Ok(view.clone());
            }
        }
        let view = Arc::new(shrink_to(open_photo(path)?, Some(VIEW_SIZE))?);
        self.remember(key, view.clone());
        Ok(view)
    }

    fn remember(&self, key: ViewKey, view: Arc<RgbImage>) {
        let mut views = self.views.lock().unwrap_or_else(|e| e.into_inner());
        views.retain(|(k, _)| k.path != key.path);
        views.push_front((key, view));
        views.truncate(CACHED_VIEWS);
    }
}

fn encode_view(img: &RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    encode_baseline_jpeg_mozjpeg(&DynamicImage::ImageRgb8(img.clone()), quality)
}

fn open_photo(path: &Path) -> Result<RgbImage, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    let img = decode_oriented_srgb(&bytes)?;
    let (width, height) = (img.width(), img.height());
    let (rgb, _, _) = to_rgb24_composited(&img, [255, 255, 255]);
    RgbImage::from_raw(width, height, rgb).ok_or_else(|| "Unexpected image size".to_string())
}

fn shrink_to(img: RgbImage, max_side: Option<u32>) -> Result<RgbImage, String> {
    let (width, height) = img.dimensions();
    let long = width.max(height);
    let Some(max) = max_side.filter(|&m| m > 0 && m < long) else {
        return Ok(img);
    };
    let scaled = |v: u32| ((f64::from(v) * f64::from(max) / f64::from(long)).round() as u32).max(1);
    let small = resize_to_exact(&DynamicImage::ImageRgb8(img), scaled(width), scaled(height))?;
    Ok(small.into_rgb8())
}

/// Coefficients that map a point of the unit square onto the quad.
fn square_to_quad(q: &[(f64, f64); 4]) -> Option<[f64; 8]> {
    let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = *q;
    let (dx1, dy1) = (x1 - x2, y1 - y2);
    let (dx2, dy2) = (x3 - x2, y3 - y2);
    let (sx, sy) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
    let det = dx1 * dy2 - dx2 * dy1;
    if !det.is_finite() || det.abs() < 1e-9 {
        return None;
    }
    let g = (sx * dy2 - dx2 * sy) / det;
    let h = (dx1 * sy - sx * dy1) / det;
    Some([
        x1 - x0 + g * x1,
        x3 - x0 + h * x3,
        x0,
        y1 - y0 + g * y1,
        y3 - y0 + h * y3,
        y0,
        g,
        h,
    ])
}

/// The corners have to go around the document without crossing over.
fn is_convex(q: &[(f64, f64); 4]) -> bool {
    let turns: Vec<f64> = (0..4)
        .map(|i| {
            let (a, b, c) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4]);
            (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0)
        })
        .collect();
    turns.iter().all(|&t| t > 0.0) || turns.iter().all(|&t| t < 0.0)
}

/// Size of the flattened document: the given shape, and at least as many pixels along each side as
/// the photo has.
fn crop_size(q: &[(f64, f64); 4], aspect: f64) -> (u32, u32) {
    let side = |a: usize, b: usize| (q[a].0 - q[b].0).hypot(q[a].1 - q[b].1);
    let width = side(0, 1).max(side(3, 2));
    let height = side(0, 3).max(side(1, 2));
    let (mut w, mut h) = if width / height > aspect {
        (width, width / aspect)
    } else {
        (height * aspect, height)
    };
    let scale = (MAX_CROP_SIDE / w.max(h))
        .min((MAX_CROP_PIXELS / (w * h)).sqrt())
        .min(1.0);
    w *= scale;
    h *= scale;
    ((w.round() as u32).max(1), (h.round() as u32).max(1))
}

/// Catmull-Rom weights for the four pixels around a position `t` between the middle two.
fn cubic_weights(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        0.5 * (-t + 2.0 * t2 - t3),
        0.5 * (2.0 - 5.0 * t2 + 3.0 * t3),
        0.5 * (t + 4.0 * t2 - 3.0 * t3),
        0.5 * (t3 - t2),
    ]
}

/// Color at a position where pixel centers have whole coordinates. White outside the photo.
fn sample_cubic(raw: &[u8], width: usize, height: usize, x: f64, y: f64) -> [f32; 3] {
    let (max_x, max_y) = (width as f64 - 1.0, height as f64 - 1.0);
    if x < -1.0 || y < -1.0 || x > max_x + 1.0 || y > max_y + 1.0 {
        return WHITE;
    }
    let (x, y) = (x.clamp(0.0, max_x), y.clamp(0.0, max_y));
    let (left, top) = (x.floor(), y.floor());
    let wx = cubic_weights((x - left) as f32);
    let wy = cubic_weights((y - top) as f32);
    let mut out = [0.0f32; 3];
    for (j, &weight_y) in wy.iter().enumerate() {
        let row = (top as isize + j as isize - 1).clamp(0, height as isize - 1) as usize * width;
        for (i, &weight_x) in wx.iter().enumerate() {
            let col = (left as isize + i as isize - 1).clamp(0, width as isize - 1) as usize;
            let at = (row + col) * 3;
            let weight = weight_x * weight_y;
            for c in 0..3 {
                out[c] += weight * f32::from(raw[at + c]);
            }
        }
    }
    out
}

fn flatten(photo: &RgbImage, crop: &DocCrop) -> Result<RgbImage, String> {
    let (width, height) = photo.dimensions();
    let quad = crop
        .corners
        .map(|c| (c.x * f64::from(width), c.y * f64::from(height)));
    let in_reach = crop
        .corners
        .iter()
        .all(|c| (-1.0..=2.0).contains(&c.x) && (-1.0..=2.0).contains(&c.y));
    if !in_reach || !is_convex(&quad) {
        return Err("The four corners do not form a document".to_string());
    }
    if !(0.05..=20.0).contains(&crop.aspect) {
        return Err("The document shape is not usable".to_string());
    }
    let [a, b, c, d, e, f, g, h] =
        square_to_quad(&quad).ok_or_else(|| "The four corners are too close".to_string())?;
    let (out_w, out_h) = crop_size(&quad, crop.aspect);

    let raw = photo.as_raw();
    let (src_w, src_h) = (width as usize, height as usize);
    let mut out = vec![0u8; out_w as usize * out_h as usize * 3];
    out.par_chunks_mut(out_w as usize * 3)
        .enumerate()
        .for_each(|(row, line)| {
            let v = (row as f64 + 0.5) / f64::from(out_h);
            for (col, px) in line.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let u = (col as f64 + 0.5) / f64::from(out_w);
                let w = g * u + h * v + 1.0;
                let x = (a * u + b * v + c) / w - 0.5;
                let y = (d * u + e * v + f) / w - 0.5;
                let color = sample_cubic(raw, src_w, src_h, x, y);
                for (p, v) in px.iter_mut().zip(color) {
                    *p = v.round().clamp(0.0, 255.0) as u8;
                }
            }
        });
    let flat = RgbImage::from_raw(out_w, out_h, out)
        .ok_or_else(|| "Unexpected document size".to_string())?;
    let (turned, _) =
        apply_manual_orientation(DynamicImage::ImageRgb8(flat), crop.turn, false, false);
    Ok(turned.into_rgb8())
}

fn luma(px: &[u8]) -> u8 {
    ((u32::from(px[0]) * 299 + u32::from(px[1]) * 587 + u32::from(px[2]) * 114 + 500) / 1000) as u8
}

/// Averages similar neighbors only, so noise goes away while strokes stay sharp.
fn reduce_noise(img: &RgbImage) -> RgbImage {
    const REACH: isize = 2;
    const TOLERANCE: i32 = 30;
    let (width, height) = (img.width() as isize, img.height() as isize);
    let src = img.as_raw();
    let mut out = src.clone();
    out.par_chunks_mut(width as usize * 3)
        .enumerate()
        .for_each(|(row, line)| {
            for (col, px) in line.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let own = [i32::from(px[0]), i32::from(px[1]), i32::from(px[2])];
                let mut sum = [0i32; 3];
                let mut total = 0i32;
                for dy in -REACH..=REACH {
                    let y = (row as isize + dy).clamp(0, height - 1);
                    for dx in -REACH..=REACH {
                        let x = (col as isize + dx).clamp(0, width - 1);
                        let at = ((y * width + x) * 3) as usize;
                        let other = [
                            i32::from(src[at]),
                            i32::from(src[at + 1]),
                            i32::from(src[at + 2]),
                        ];
                        let far = (0..3).map(|c| (own[c] - other[c]).abs()).max().unwrap_or(0);
                        let weight = (TOLERANCE - far).max(0);
                        for c in 0..3 {
                            sum[c] += weight * other[c];
                        }
                        total += weight;
                    }
                }
                for c in 0..3 {
                    px[c] = ((sum[c] + total / 2) / total) as u8;
                }
            }
        });
    RgbImage::from_raw(img.width(), img.height(), out).unwrap_or_else(|| img.clone())
}

fn adjust_light(img: &mut RgbImage, brightness: u8, contrast: u8) {
    if brightness == 0 && contrast == 0 {
        return;
    }
    let lift = 1.0 / (1.0 + f32::from(brightness.min(100)) / 100.0);
    let gain = 1.0 + f32::from(contrast.min(100)) / 100.0;
    let table: Vec<u8> = (0..=255u8)
        .map(|v| {
            let light = (f32::from(v) / 255.0).powf(lift);
            (((light - 0.5) * gain + 0.5) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8
        })
        .collect();
    img.par_iter_mut().for_each(|v| *v = table[usize::from(*v)]);
}

/// Light sharpening of the brightness only, so colors do not shift.
fn sharpen(img: &RgbImage) -> RgbImage {
    const AMOUNT: i32 = 6;
    let (width, height) = (img.width() as usize, img.height() as usize);
    let gray: Vec<i32> = img
        .as_raw()
        .par_chunks_exact(3)
        .map(|px| i32::from(luma(px)))
        .collect();
    let mut out = img.as_raw().clone();
    out.par_chunks_mut(width * 3)
        .enumerate()
        .for_each(|(row, line)| {
            let rows = [row.saturating_sub(1), row, (row + 1).min(height - 1)];
            for (col, px) in line.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let cols = [col.saturating_sub(1), col, (col + 1).min(width - 1)];
                let mut soft = 0;
                for (r, wr) in rows.iter().zip([1, 2, 1]) {
                    for (c, wc) in cols.iter().zip([1, 2, 1]) {
                        soft += wr * wc * gray[r * width + c];
                    }
                }
                let detail = (16 * gray[row * width + col] - soft) * AMOUNT / 80;
                for v in px {
                    *v = (i32::from(*v) + detail).clamp(0, 255) as u8;
                }
            }
        });
    RgbImage::from_raw(img.width(), img.height(), out).unwrap_or_else(|| img.clone())
}

/// Compares every pixel with the average around it, so shadows do not turn black.
fn to_black_and_white(img: &mut RgbImage) {
    let (width, height) = (img.width() as usize, img.height() as usize);
    let gray: Vec<u8> = img.as_raw().par_chunks_exact(3).map(luma).collect();
    let stride = width + 1;
    let mut sums = vec![0u64; stride * (height + 1)];
    for y in 0..height {
        let mut line = 0u64;
        for x in 0..width {
            line += u64::from(gray[y * width + x]);
            sums[(y + 1) * stride + x + 1] = sums[y * stride + x + 1] + line;
        }
    }
    let reach = (width.max(height) / 40).max(4);
    img.as_mut()
        .par_chunks_mut(width * 3)
        .enumerate()
        .for_each(|(y, line)| {
            let (y0, y1) = (y.saturating_sub(reach), (y + reach + 1).min(height));
            for (x, px) in line.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let (x0, x1) = (x.saturating_sub(reach), (x + reach + 1).min(width));
                let sum = sums[y1 * stride + x1] + sums[y0 * stride + x0]
                    - sums[y0 * stride + x1]
                    - sums[y1 * stride + x0];
                let count = ((x1 - x0) * (y1 - y0)) as u64;
                let ink = u64::from(gray[y * width + x]) * count * 100 < sum * 85;
                px.fill(if ink { 0 } else { 255 });
            }
        });
}

fn apply_look(mut img: RgbImage, look: &DocLook) -> RgbImage {
    if look.denoise {
        img = reduce_noise(&img);
    }
    adjust_light(&mut img, look.brightness, look.contrast);
    if look.sharpen {
        img = sharpen(&img);
    }
    match look.color {
        DocColor::Original => {}
        DocColor::Gray => img.par_chunks_exact_mut(3).for_each(|px| px.fill(luma(px))),
        DocColor::Bw => to_black_and_white(&mut img),
    }
    img
}

/// Full-resolution result for one document.
fn render(crop: &DocCrop, look: &DocLook, max_side: Option<u32>) -> Result<DynamicImage, String> {
    let flat = {
        let photo = open_photo(Path::new(&crop.input_path))?;
        flatten(&photo, crop)?
    };
    Ok(DynamicImage::ImageRgb8(apply_look(
        shrink_to(flat, max_side)?,
        look,
    )))
}

/// A straightened document ready for a PDF, with its size on paper in points.
struct PaperImage {
    jpeg_bytes: Vec<u8>,
    px: (u32, u32),
    size: (f64, f64),
    is_card: bool,
}

impl PaperImage {
    /// Uses the real size of the document when its shape is known, otherwise A4 height.
    fn new(img: &DynamicImage, quality: u8) -> Result<Self, String> {
        let px = (img.width(), img.height());
        let ratio = f64::from(px.0) / f64::from(px.1);
        let long_ratio = ratio.max(1.0 / ratio);
        let near = |(short, long): (f64, f64)| (long_ratio / (long / short) - 1.0).abs() < 0.01;
        let is_card = near(CARD_POINTS);
        let (short, long) = if near(A4_POINTS) {
            A4_POINTS
        } else if is_card {
            CARD_POINTS
        } else {
            (A4_POINTS.1 / long_ratio, A4_POINTS.1)
        };
        Ok(Self {
            jpeg_bytes: encode_baseline_jpeg_mozjpeg(img, quality)?,
            px,
            size: if ratio > 1.0 {
                (long, short)
            } else {
                (short, long)
            },
            is_card,
        })
    }

    fn placed(self, x: f64, y: f64, size: (f64, f64)) -> PdfImage {
        PdfImage {
            jpeg_bytes: self.jpeg_bytes,
            px_w: self.px.0,
            px_h: self.px.1,
            draw_w: size.0,
            draw_h: size.1,
            draw_x: x,
            draw_y: y,
        }
    }

    /// A page of exactly the document's size.
    fn own_page(self) -> PdfPage {
        let (width, height) = self.size;
        PdfPage {
            width,
            height,
            images: vec![self.placed(0.0, 0.0, (width, height))],
        }
    }

    /// An A4 page for this document alone; anything that is not A4 is fitted inside the margins.
    fn own_sheet(self) -> PdfPage {
        let (w, h) = self.size;
        let (short, long) = A4_POINTS;
        let (width, height) = if w > h { (long, short) } else { (short, long) };
        let is_full = (w - width).abs() < 0.01 && (h - height).abs() < 0.01;
        let scale = if is_full {
            1.0
        } else {
            ((width - 2.0 * SHEET_MARGIN) / w).min((height - 2.0 * SHEET_MARGIN) / h)
        };
        let size = (w * scale, h * scale);
        let image = self.placed((width - size.0) / 2.0, (height - size.1) / 2.0, size);
        PdfPage {
            width,
            height,
            images: vec![image],
        }
    }
}

/// Bottom left corners for cards sharing one upright A4 sheet, or `None` when they do not fit.
/// One column while there is room, so both sides of a card lie above each other; then rows.
fn place_cards(sizes: &[(f64, f64)]) -> Option<Vec<(f64, f64)>> {
    let (sheet_w, sheet_h) = A4_POINTS;
    let room = (sheet_w - 2.0 * SHEET_MARGIN, sheet_h - 2.0 * SHEET_MARGIN);
    let width_of = |row: &[(f64, f64)]| {
        row.iter().map(|s| s.0).sum::<f64>() + CARD_GAP * (row.len() - 1) as f64
    };
    let height_of = |row: &[(f64, f64)]| row.iter().map(|s| s.1).fold(0.0, f64::max);
    let total = |rows: &[Vec<(f64, f64)>]| {
        rows.iter().map(|r| height_of(r)).sum::<f64>() + CARD_GAP * (rows.len() - 1) as f64
    };

    let mut rows: Vec<Vec<(f64, f64)>> = sizes.iter().map(|s| vec![*s]).collect();
    if total(&rows) > room.1 {
        rows = Vec::new();
        for size in sizes {
            match rows.last_mut() {
                Some(row) if width_of(row) + CARD_GAP + size.0 <= room.0 => row.push(*size),
                _ => rows.push(vec![*size]),
            }
        }
        if total(&rows) > room.1 {
            return None;
        }
    }

    let mut places = Vec::with_capacity(sizes.len());
    let mut top = (sheet_h + total(&rows)) / 2.0;
    for row in &rows {
        let mut x = (sheet_w - width_of(row)) / 2.0;
        for (w, h) in row {
            places.push((x, top - h));
            x += w + CARD_GAP;
        }
        top -= height_of(row) + CARD_GAP;
    }
    Some(places)
}

fn card_sheet(cards: Vec<PaperImage>) -> Option<PdfPage> {
    let sizes: Vec<_> = cards.iter().map(|c| c.size).collect();
    let places = place_cards(&sizes)?;
    let (width, height) = A4_POINTS;
    let images = cards
        .into_iter()
        .zip(places)
        .map(|(card, (x, y))| {
            let size = card.size;
            card.placed(x, y, size)
        })
        .collect();
    Some(PdfPage {
        width,
        height,
        images,
    })
}

/// Keeps the order of the list; cards that follow each other share a sheet while they fit.
fn lay_out(images: Vec<PaperImage>, a4_sheets: bool) -> Vec<PdfPage> {
    if !a4_sheets {
        return images.into_iter().map(PaperImage::own_page).collect();
    }
    let mut pages = Vec::new();
    let mut cards: Vec<PaperImage> = Vec::new();
    for image in images {
        let mut sizes: Vec<_> = cards.iter().map(|c| c.size).collect();
        sizes.push(image.size);
        if !cards.is_empty() && (!image.is_card || place_cards(&sizes).is_none()) {
            pages.extend(card_sheet(std::mem::take(&mut cards)));
        }
        if image.is_card {
            cards.push(image);
        } else {
            pages.push(image.own_sheet());
        }
    }
    if !cards.is_empty() {
        pages.extend(card_sheet(cards));
    }
    pages
}

/// Saves next to the photo (in `RustPix_Crop`) or in the chosen folder, always as a new file.
fn save_beside(
    input: &Path,
    options: &DocExportOptions,
    ext: &str,
    bytes: &[u8],
    size: (u32, u32),
) -> Result<DocSavedFile, String> {
    let dir = match options.output_dir.as_deref().filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => input
            .parent()
            .ok_or_else(|| "Choose an output folder first".to_string())?
            .join(OUTPUT_DIR_NAME),
    };
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("document");
    let path = write_new_file(&dir, &format!("{stem}_crop"), ext, bytes)?;
    Ok(DocSavedFile {
        path: path.to_string_lossy().to_string(),
        width: size.0,
        height: size.1,
        size: bytes.len() as u64,
    })
}

pub fn save_one(
    crop: &DocCrop,
    look: &DocLook,
    options: &DocExportOptions,
) -> Result<DocSavedFile, String> {
    let img = render(crop, look, options.max_side)?;
    let quality = options.quality.clamp(1, 100);
    let (ext, bytes) = match options.format {
        DocFormat::Jpg => (
            "jpg",
            encode_jpeg_mozjpeg(&img, quality, [255, 255, 255], None)?,
        ),
        // PNG keeps every pixel, so the quality setting does not apply.
        DocFormat::Png => ("png", encode_png_quant_oxipng(&img, 100, 1, None)?),
        DocFormat::Pdf => (
            "pdf",
            build_pdf(&lay_out(
                vec![PaperImage::new(&img, quality)?],
                options.a4_sheets,
            )),
        ),
    };
    let size = (img.width(), img.height());
    save_beside(Path::new(&crop.input_path), options, ext, &bytes, size)
}

pub fn save_pdf(
    crops: &[DocCrop],
    look: &DocLook,
    options: &DocExportOptions,
    on_page: impl Fn(usize),
) -> Result<DocSavedFile, String> {
    let first = crops
        .first()
        .ok_or_else(|| "Add at least one document".to_string())?;
    let mut images = Vec::with_capacity(crops.len());
    for (index, crop) in crops.iter().enumerate() {
        let img = render(crop, look, options.max_side)?;
        images.push(PaperImage::new(&img, options.quality.clamp(1, 100))?);
        on_page(index + 1);
    }
    let size = images[0].px;
    let bytes = build_pdf(&lay_out(images, options.a4_sheets));
    save_beside(Path::new(&first.input_path), options, "pdf", &bytes, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, Rgb};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("rustpix-doc-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const QUAD: [(f64, f64); 4] = [(120.0, 80.0), (520.0, 130.0), (560.0, 420.0), (60.0, 360.0)];
    const COLORS: [[u8; 3]; 4] = [[220, 30, 30], [30, 200, 30], [30, 30, 220], [230, 210, 30]];

    /// A photo of a sheet with a different color in each quarter, lying on a gray table.
    fn photo_of_sheet() -> RgbImage {
        let [a, b, c, d, e, f, g, h] = square_to_quad(&QUAD).unwrap();
        let mut img = RgbImage::from_pixel(640, 480, Rgb([110, 110, 110]));
        for j in 0..2400 {
            for i in 0..2400 {
                let (u, v) = (f64::from(i) / 2400.0, f64::from(j) / 2400.0);
                let w = g * u + h * v + 1.0;
                let x = ((a * u + b * v + c) / w) as u32;
                let y = ((d * u + e * v + f) / w) as u32;
                let quarter = match (u < 0.5, v < 0.5) {
                    (true, true) => 0,
                    (false, true) => 1,
                    (false, false) => 2,
                    (true, false) => 3,
                };
                img.put_pixel(x, y, Rgb(COLORS[quarter]));
            }
        }
        img
    }

    fn crop_of(path: &Path, turn: u16) -> DocCrop {
        DocCrop {
            input_path: path.to_string_lossy().to_string(),
            corners: QUAD.map(|(x, y)| Corner {
                x: x / 640.0,
                y: y / 480.0,
            }),
            aspect: std::f64::consts::SQRT_2,
            turn,
        }
    }

    fn options(format: DocFormat, max_side: Option<u32>) -> DocExportOptions {
        DocExportOptions {
            format,
            quality: 95,
            max_side,
            a4_sheets: false,
            output_dir: None,
        }
    }

    fn close(actual: &Rgb<u8>, expected: [u8; 3], tolerance: u8) -> bool {
        actual
            .0
            .iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= tolerance)
    }

    #[test]
    fn flatten_straightens_the_sheet_and_leaves_no_table() {
        let flat = flatten(&photo_of_sheet(), &crop_of(Path::new("x"), 0)).unwrap();
        let (w, h) = flat.dimensions();
        assert!((f64::from(w) / f64::from(h) - std::f64::consts::SQRT_2).abs() < 0.01);
        assert!(w >= 503, "keeps the pixels of the longest side, got {w}");
        for (x, y, quarter) in [
            (0.02, 0.02, 0),
            (0.98, 0.02, 1),
            (0.98, 0.98, 2),
            (0.02, 0.98, 3),
            (0.47, 0.47, 0),
            (0.53, 0.53, 2),
        ] {
            let px = flat.get_pixel((x * f64::from(w)) as u32, (y * f64::from(h)) as u32);
            assert!(close(px, COLORS[quarter], 3), "at {x},{y}: {px:?}");
        }
    }

    #[test]
    fn turn_is_clockwise() {
        let flat = flatten(&photo_of_sheet(), &crop_of(Path::new("x"), 90)).unwrap();
        assert!(flat.height() > flat.width());
        // The top-left quarter moves to the top right.
        assert!(close(flat.get_pixel(flat.width() - 8, 8), COLORS[0], 3));
    }

    #[test]
    fn untouched_rectangle_keeps_every_pixel() {
        let mut photo = RgbImage::new(60, 40);
        for (x, y, px) in photo.enumerate_pixels_mut() {
            *px = Rgb([(x * 4) as u8, (y * 6) as u8, ((x * y) % 251) as u8]);
        }
        let whole = DocCrop {
            input_path: String::new(),
            corners: [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(x, y)| Corner { x, y }),
            aspect: 1.5,
            turn: 0,
        };
        assert_eq!(flatten(&photo, &whole).unwrap(), photo);
    }

    #[test]
    fn crossed_corners_and_bad_shapes_are_refused() {
        let photo = RgbImage::new(100, 100);
        let mut crop = crop_of(Path::new("x"), 0);
        crop.corners.swap(0, 1);
        assert!(flatten(&photo, &crop).is_err());
        let mut crop = crop_of(Path::new("x"), 0);
        crop.aspect = f64::NAN;
        assert!(flatten(&photo, &crop).is_err());
        let mut crop = crop_of(Path::new("x"), 0);
        crop.corners[0].x = -1e9;
        assert!(flatten(&photo, &crop).is_err());
    }

    #[test]
    fn outside_the_photo_is_white() {
        let photo = RgbImage::from_pixel(100, 100, Rgb([10, 10, 10]));
        let crop = DocCrop {
            input_path: String::new(),
            corners: [(-0.2, 0.0), (0.8, 0.0), (0.8, 1.0), (-0.2, 1.0)]
                .map(|(x, y)| Corner { x, y }),
            aspect: 1.0,
            turn: 0,
        };
        let flat = flatten(&photo, &crop).unwrap();
        assert_eq!(flat.get_pixel(5, 50).0, [255, 255, 255]);
        assert_eq!(flat.get_pixel(60, 50).0, [10, 10, 10]);
    }

    #[test]
    fn default_look_changes_nothing_and_bw_ignores_a_shadow() {
        let mut page = RgbImage::new(400, 400);
        for (x, y, px) in page.enumerate_pixels_mut() {
            let paper = 240 - x / 3; // Light falls off to the right.
            let ink = x % 40 < 4 && y % 20 < 14;
            *px = Rgb([(if ink { paper / 3 } else { paper }) as u8; 3]);
        }
        assert_eq!(apply_look(page.clone(), &DocLook::default()), page);

        let look = DocLook {
            color: DocColor::Bw,
            ..DocLook::default()
        };
        let bw = apply_look(page, &look);
        assert_eq!(bw.get_pixel(20, 200).0, [255; 3]);
        assert_eq!(
            bw.get_pixel(380, 200).0,
            [255; 3],
            "shadowed paper stays white"
        );
        assert_eq!(bw.get_pixel(1, 205).0, [0; 3]);
        assert_eq!(bw.get_pixel(361, 205).0, [0; 3]);
    }

    #[test]
    fn light_controls_brighten_and_spread() {
        let mut img = RgbImage::from_fn(2, 1, |x, _| Rgb([if x == 0 { 90 } else { 170 }; 3]));
        let before = img.clone();
        adjust_light(&mut img, 40, 0);
        assert!(img.get_pixel(0, 0)[0] > 90 && img.get_pixel(1, 0)[0] > 170);
        let mut img = before;
        adjust_light(&mut img, 0, 50);
        assert!(img.get_pixel(0, 0)[0] < 90 && img.get_pixel(1, 0)[0] > 170);
    }

    #[test]
    fn saves_every_format_without_replacing_anything() {
        let dir = TempDir::new("save");
        let input = dir.0.join("cccd.png");
        photo_of_sheet().save(&input).unwrap();
        let original = fs::read(&input).unwrap();
        let crop = crop_of(&input, 0);
        let look = DocLook::default();

        let first = save_one(&crop, &look, &options(DocFormat::Jpg, None)).unwrap();
        let second = save_one(&crop, &look, &options(DocFormat::Jpg, Some(200))).unwrap();
        assert!(first.path.ends_with("cccd_crop.jpg"));
        assert!(second.path.ends_with("cccd_crop-2.jpg"));
        assert_eq!(second.width, 200);
        let reopened = image::open(&first.path).unwrap();
        assert_eq!(reopened.dimensions(), (first.width, first.height));

        let png = save_one(&crop, &look, &options(DocFormat::Png, None)).unwrap();
        assert_eq!(
            image::open(&png.path).unwrap().to_rgb8(),
            flatten(&open_photo(&input).unwrap(), &crop).unwrap(),
            "PNG is lossless"
        );

        let pdf = save_one(&crop, &look, &options(DocFormat::Pdf, None)).unwrap();
        let text = String::from_utf8_lossy(&fs::read(&pdf.path).unwrap()).to_string();
        assert!(text.starts_with("%PDF-1.4") && text.contains("/MediaBox [0 0 841.89 595.28]"));

        let pages = std::cell::RefCell::new(Vec::new());
        let book = save_pdf(
            &[crop.clone(), crop_of(&input, 90)],
            &look,
            &options(DocFormat::Pdf, None),
            |n| pages.borrow_mut().push(n),
        )
        .unwrap();
        assert!(book.path.ends_with("cccd_crop-2.pdf"));
        assert_eq!(*pages.borrow(), [1, 2]);
        let text = String::from_utf8_lossy(&fs::read(&book.path).unwrap()).to_string();
        assert!(text.contains("/Count 2"));
        assert_eq!(fs::read(&input).unwrap(), original);
    }

    #[test]
    fn folder_scan_skips_vectors_and_earlier_results() {
        let dir = TempDir::new("scan");
        let own = dir.0.join(OUTPUT_DIR_NAME);
        fs::create_dir_all(&own).unwrap();
        for path in [
            dir.0.join("a.jpg"),
            dir.0.join("b.svg"),
            own.join("a_crop.jpg"),
        ] {
            fs::write(path, b"x").unwrap();
        }
        let names: Vec<String> = scan_images(&[dir.0.to_string_lossy().to_string()])
            .into_iter()
            .map(|i| i.file_name)
            .collect();
        assert_eq!(names, ["a.jpg"]);
    }

    #[test]
    fn preview_reuses_the_opened_photo_and_notices_changes() {
        let dir = TempDir::new("cache");
        let input = dir.0.join("sheet.png");
        photo_of_sheet().save(&input).unwrap();
        let cache = DocCache::default();
        let source = cache.load(&input).unwrap();
        assert_eq!((source.width, source.height), (640, 480));
        assert!(source.view_url.starts_with("data:image/jpeg;base64,"));
        let crop = crop_of(&input, 0);
        let before = cache.preview(&crop, &DocLook::default()).unwrap();
        RgbImage::from_pixel(640, 480, Rgb([1, 2, 3]))
            .save(&input)
            .unwrap();
        assert_ne!(cache.preview(&crop, &DocLook::default()).unwrap(), before);
    }

    fn paper(w: u32, h: u32) -> PaperImage {
        PaperImage::new(&DynamicImage::new_rgb8(w, h), 80).unwrap()
    }

    #[test]
    fn both_sides_of_a_card_share_a_sheet_in_real_size() {
        let pages = lay_out(vec![paper(856, 540), paper(856, 540)], true);
        assert_eq!(pages.len(), 1);
        assert_eq!((pages[0].width, pages[0].height), A4_POINTS);
        let [front, back] = &pages[0].images[..] else {
            panic!("expected two cards");
        };
        for card in [front, back] {
            assert_eq!((card.draw_w, card.draw_h), (CARD_POINTS.1, CARD_POINTS.0));
        }
        assert_eq!(front.draw_x, back.draw_x);
        assert!(front.draw_y >= back.draw_y + back.draw_h + CARD_GAP - 0.01);
    }

    #[test]
    fn sheets_keep_the_order_and_never_overlap_cards() {
        let mut list: Vec<_> = (0..11).map(|_| paper(856, 540)).collect();
        list.push(paper(540, 856));
        list.push(paper(1000, 1414));
        list.push(paper(800, 500 * 3));
        list.push(paper(856, 540));
        let pages = lay_out(list, true);
        let counts: Vec<usize> = pages.iter().map(|p| p.images.len()).collect();
        assert_eq!(counts, [8, 4, 1, 1, 1]);
        for page in &pages {
            for (i, a) in page.images.iter().enumerate() {
                assert!(a.draw_x >= -0.01 && a.draw_x + a.draw_w <= page.width + 0.01);
                assert!(a.draw_y >= -0.01 && a.draw_y + a.draw_h <= page.height + 0.01);
                for b in &page.images[i + 1..] {
                    assert!(
                        a.draw_x + a.draw_w <= b.draw_x
                            || b.draw_x + b.draw_w <= a.draw_x
                            || a.draw_y + a.draw_h <= b.draw_y
                            || b.draw_y + b.draw_h <= a.draw_y
                    );
                }
            }
        }
    }
}
