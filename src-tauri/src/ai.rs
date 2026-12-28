use crate::color;
use crate::config::{portable_app_dir, write_bytes_atomic_raw};
use crate::processor::encoders::{encode_jpeg_mozjpeg, encode_png_quant_oxipng, encode_webp};
use crate::processor::metadata::read_exif_orientation;
use crate::processor::transforms::{
    apply_exif_and_decoder_orientation, parse_hex_rgb, resize_to_exact,
};
use crate::svg_opt;
use image::{DynamicImage, GenericImageView, RgbImage, Rgba, RgbaImage};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::Emitter;
use tract_onnx::prelude::*;

pub type CompiledPlan = TypedRunnableModel;

const U2NETP_INPUT_SIZE: usize = 320;
const ESRGAN_TILE: usize = 128;
const ESRGAN_OVERLAP: usize = 16;
const ESRGAN_STEP: usize = ESRGAN_TILE - ESRGAN_OVERLAP * 2; // 96
const ESRGAN_OUT_SCALE: usize = 4;
const MAX_UPSCALE_DIM: u32 = 2048;
const MAX_UPSCALE_PIXELS: u64 = 2_500_000;
const MIN_MODEL_BYTES: u64 = 100_000;

#[derive(Debug, Clone, Copy)]
pub struct AiModelSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    pub license: &'static str,
    pub approx_mb: f64,
    pub url: &'static str,
}

pub const AI_MODELS: [AiModelSpec; 2] = [
    AiModelSpec {
        id: "u2netp",
        name: "U2Netp (Background Removal)",
        filename: "u2netp.onnx",
        license: "Apache-2.0",
        approx_mb: 4.7,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2netp.onnx",
    },
    AiModelSpec {
        id: "realesrgan-x4v3",
        name: "Real-ESRGAN General x4v3 (Upscale)",
        filename: "realesr-general-x4v3.onnx",
        license: "BSD-3-Clause",
        approx_mb: 4.8,
        url: "https://huggingface.co/qualcomm/Real-ESRGAN-General-x4v3/resolve/9eb8cbe2162ed22166fc826437bf702716ff4838/Real-ESRGAN-General-x4v3.onnx",
    },
];

pub fn find_model_spec(model_id: &str) -> Result<AiModelSpec, String> {
    let needle = model_id.trim();
    AI_MODELS
        .iter()
        .copied()
        .find(|m| m.id == needle)
        .ok_or_else(|| format!("Unknown AI model id: {needle}"))
}

pub struct AiModelCache {
    plans: Mutex<HashMap<String, Arc<CompiledPlan>>>,
}

impl AiModelCache {
    pub fn new() -> Self {
        Self {
            plans: Mutex::new(HashMap::new()),
        }
    }

    pub fn invalidate(&self, model_id: &str) {
        if let Ok(mut guard) = self.plans.lock() {
            guard.remove(model_id);
        }
    }

    pub fn get_or_load(
        &self,
        model_id: &str,
        model_path: &Path,
        input_shape: [usize; 4],
    ) -> Result<Arc<CompiledPlan>, String> {
        {
            let guard = self
                .plans
                .lock()
                .map_err(|_| "AI model cache lock poisoned".to_string())?;
            if let Some(plan) = guard.get(model_id) {
                return Ok(Arc::clone(plan));
            }
        }

        if !model_path.exists() {
            return Err(format!(
                "AI model '{model_id}' is not installed yet. Download or import it into: {}",
                model_path.display()
            ));
        }

        let loaded = tract_onnx::onnx()
            .model_for_path(model_path)
            .map_err(|e| format!("Failed to load ONNX model {model_id}: {e}"))?
            .with_input_fact(0, f32::fact(input_shape).into())
            .map_err(|e| format!("Failed to bind input shape for {model_id}: {e}"))?
            .into_optimized()
            .map_err(|e| format!("Failed to optimize ONNX graph for {model_id}: {e}"))?
            .into_runnable()
            .map_err(|e| format!("Failed to build runnable plan for {model_id}: {e}"))?;

        let mut guard = self
            .plans
            .lock()
            .map_err(|_| "AI model cache lock poisoned".to_string())?;
        let entry = guard.entry(model_id.to_string()).or_insert(loaded);
        Ok(Arc::clone(entry))
    }
}

impl Default for AiModelCache {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AiModelStatus {
    pub id: String,
    pub name: String,
    pub filename: String,
    pub license: String,
    pub approx_mb: f64,
    pub url: String,
    pub path: String,
    pub installed: bool,
    pub size_bytes: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiModelDownloadProgress {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiTaskProgress {
    pub task: String,
    pub current: usize,
    pub total: usize,
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct AiImageResult {
    pub input_path: String,
    pub output_path: String,
    pub model_id: String,
    pub width: u32,
    pub height: u32,
    pub original_size: u64,
    pub file_size: u64,
    pub elapsed_ms: u128,
}

pub fn portable_models_dir() -> Result<PathBuf, String> {
    Ok(portable_app_dir()?.join("models"))
}

fn model_path_for(spec: AiModelSpec) -> Result<PathBuf, String> {
    Ok(portable_models_dir()?.join(spec.filename))
}

fn status_from_spec(spec: AiModelSpec, path: &Path, sha256: Option<String>) -> AiModelStatus {
    let meta = fs::metadata(path).ok();
    let size_bytes = meta.as_ref().map_or(0, |m| m.len());
    let installed = meta.is_some_and(|m| m.is_file() && size_bytes >= MIN_MODEL_BYTES);
    AiModelStatus {
        id: spec.id.to_string(),
        name: spec.name.to_string(),
        filename: spec.filename.to_string(),
        license: spec.license.to_string(),
        approx_mb: spec.approx_mb,
        url: spec.url.to_string(),
        path: path.to_string_lossy().to_string(),
        installed,
        size_bytes,
        sha256,
    }
}

pub fn get_models_status() -> Result<Vec<AiModelStatus>, String> {
    let mut out = Vec::with_capacity(AI_MODELS.len());
    for spec in AI_MODELS {
        let path = model_path_for(spec)?;
        out.push(status_from_spec(spec, &path, None));
    }
    Ok(out)
}

fn sha256_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

pub fn download_model(
    app: Option<&tauri::AppHandle>,
    cache: &AiModelCache,
    model_id: &str,
) -> Result<AiModelStatus, String> {
    let spec = find_model_spec(model_id)?;
    let target_path = model_path_for(spec)?;
    let models_dir = target_path
        .parent()
        .ok_or_else(|| "Invalid models directory".to_string())?;
    fs::create_dir_all(models_dir)
        .map_err(|e| format!("Failed to create models dir {}: {e}", models_dir.display()))?;

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let part_path = models_dir.join(format!("{}.{nonce}.part", spec.filename));

    let download_result = (|| -> Result<String, String> {
        let response = ureq::get(spec.url)
            .call()
            .map_err(|e| format!("Failed to download {}: {e}", spec.name))?;
        let total_bytes = response.body().content_length();
        let mut reader = response.into_body().into_reader();
        let mut file = fs::File::create(&part_path)
            .map_err(|e| format!("Failed to create temp model file: {e}"))?;

        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        let mut downloaded_bytes = 0u64;
        let mut last_emit = Instant::now();

        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("Network read error while downloading {}: {e}", spec.name))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("Disk write error while saving {}: {e}", spec.name))?;
            hasher.update(&buf[..n]);
            downloaded_bytes += n as u64;

            if let Some(handle) = app {
                if last_emit.elapsed().as_millis() >= 150 {
                    last_emit = Instant::now();
                    let percent = total_bytes.and_then(|t| {
                        (t > 0).then(|| ((downloaded_bytes.saturating_mul(100)) / t).min(100) as u8)
                    });
                    let _ = handle.emit(
                        "ai-model-download-progress",
                        AiModelDownloadProgress {
                            model_id: spec.id.to_string(),
                            downloaded_bytes,
                            total_bytes,
                            percent,
                        },
                    );
                }
            }
        }

        file.flush()
            .map_err(|e| format!("Failed to flush downloaded model: {e}"))?;
        drop(file);

        if downloaded_bytes < MIN_MODEL_BYTES {
            return Err(format!(
                "Downloaded file too small ({downloaded_bytes} bytes); aborted."
            ));
        }

        // Validate ONNX structure before promoting .part into place
        tract_onnx::onnx()
            .model_for_path(&part_path)
            .map_err(|e| format!("Downloaded file is not a valid ONNX model: {e}"))?;

        if let Some(handle) = app {
            let _ = handle.emit(
                "ai-model-download-progress",
                AiModelDownloadProgress {
                    model_id: spec.id.to_string(),
                    downloaded_bytes,
                    total_bytes: Some(total_bytes.unwrap_or(downloaded_bytes)),
                    percent: Some(100),
                },
            );
        }

        let digest = sha256_to_hex(&hasher.finalize());
        if target_path.exists() {
            let _ = fs::remove_file(&target_path);
        }
        fs::rename(&part_path, &target_path)
            .map_err(|e| format!("Failed to finalize model {}: {e}", target_path.display()))?;
        Ok(digest)
    })();

    match download_result {
        Ok(sha256) => {
            cache.invalidate(spec.id);
            Ok(status_from_spec(spec, &target_path, Some(sha256)))
        }
        Err(err) => {
            let _ = fs::remove_file(&part_path);
            Err(err)
        }
    }
}

pub fn import_model_file(
    cache: &AiModelCache,
    model_id: &str,
    src_path: &Path,
) -> Result<AiModelStatus, String> {
    let spec = find_model_spec(model_id)?;
    if !src_path.is_file() {
        return Err(format!("Model file does not exist: {}", src_path.display()));
    }
    let meta = fs::metadata(src_path)
        .map_err(|e| format!("Failed to inspect {}: {e}", src_path.display()))?;
    if meta.len() < MIN_MODEL_BYTES {
        return Err("Selected ONNX file is too small to be a valid AI model.".to_string());
    }

    tract_onnx::onnx()
        .model_for_path(src_path)
        .map_err(|e| format!("Invalid ONNX model file: {e}"))?;

    let target_path = model_path_for(spec)?;
    let models_dir = target_path
        .parent()
        .ok_or_else(|| "Invalid models directory".to_string())?;
    fs::create_dir_all(models_dir)
        .map_err(|e| format!("Failed to create models dir {}: {e}", models_dir.display()))?;

    let bytes =
        fs::read(src_path).map_err(|e| format!("Failed to read {}: {e}", src_path.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = sha256_to_hex(&hasher.finalize());

    write_bytes_atomic_raw(&target_path, &bytes)?;
    cache.invalidate(spec.id);
    Ok(status_from_spec(spec, &target_path, Some(sha256)))
}

pub fn delete_model(cache: &AiModelCache, model_id: &str) -> Result<AiModelStatus, String> {
    let spec = find_model_spec(model_id)?;
    let target_path = model_path_for(spec)?;
    cache.invalidate(spec.id);
    if target_path.exists() {
        fs::remove_file(&target_path)
            .map_err(|e| format!("Failed to remove model {}: {e}", target_path.display()))?;
    }
    Ok(status_from_spec(spec, &target_path, None))
}

fn decode_raster_srgb(input_path: &Path) -> Result<(DynamicImage, u64), String> {
    if !input_path.exists() {
        return Err(format!(
            "Input file does not exist: {}",
            input_path.display()
        ));
    }
    let bytes = fs::read(input_path)
        .map_err(|e| format!("Failed to read {}: {e}", input_path.display()))?;
    if svg_opt::is_svg(&bytes, Some(input_path)) {
        return Err("AI tools require a raster image (PNG, JPEG, WebP, etc.)".to_string());
    }
    let orig_size = bytes.len() as u64;
    let exif_ori = read_exif_orientation(&bytes);
    let (img, decoded_meta) = color::decode_with_metadata(&bytes)?;
    let (oriented, _) =
        apply_exif_and_decoder_orientation(img, exif_ori, decoded_meta.decoder_orientation);
    let (srgb, _) = color::normalize_to_srgb(oriented, decoded_meta.icc_profile.as_deref());
    Ok((srgb, orig_size))
}

fn encode_ai_output(
    img: &DynamicImage,
    format: &str,
    quality: u8,
    jpeg_bg: [u8; 3],
) -> Result<Vec<u8>, String> {
    match format.trim().to_ascii_lowercase().as_str() {
        "jpeg" | "jpg" => encode_jpeg_mozjpeg(img, quality, jpeg_bg, None),
        "webp" => encode_webp(img, quality),
        _ => encode_png_quant_oxipng(img, quality, 2, None),
    }
}

pub fn normalize_saliency_matte(raw: &[f32], len: usize) -> Vec<u8> {
    let slice = &raw[..raw.len().min(len)];
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for &v in slice {
        if v.is_finite() {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
    }
    let span = (max_v - min_v).max(1e-6);
    let mut out = vec![0u8; len];
    for (idx, &v) in slice.iter().enumerate() {
        let norm = if v.is_finite() {
            ((v - min_v) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        out[idx] = (norm * 255.0).round() as u8;
    }
    out
}

pub fn compute_tile_starts(dim: usize, tile: usize, step: usize) -> Vec<usize> {
    if dim <= tile {
        return vec![0];
    }
    let mut starts = Vec::new();
    let mut pos = 0usize;
    while pos + tile < dim {
        starts.push(pos);
        pos += step;
    }
    let last = dim.saturating_sub(tile);
    if starts.last().copied() != Some(last) {
        starts.push(last);
    }
    starts
}

pub fn remove_background(
    cache: &AiModelCache,
    input_path: &Path,
    output_path: &Path,
    bg_mode: &str,
    bg_color: &str,
    format: &str,
    quality: u8,
) -> Result<AiImageResult, String> {
    let started = Instant::now();
    let spec = find_model_spec("u2netp")?;
    let model_path = model_path_for(spec)?;
    let plan = cache.get_or_load(
        spec.id,
        &model_path,
        [1, 3, U2NETP_INPUT_SIZE, U2NETP_INPUT_SIZE],
    )?;

    let (orig_img, orig_size) = decode_raster_srgb(input_path)?;
    let (orig_w, orig_h) = orig_img.dimensions();

    let resized = resize_to_exact(
        &orig_img,
        U2NETP_INPUT_SIZE as u32,
        U2NETP_INPUT_SIZE as u32,
    )?;
    let rgb320 = resized.to_rgb8();

    let plane = U2NETP_INPUT_SIZE * U2NETP_INPUT_SIZE;
    let mut input_buf = vec![0.0f32; 3 * plane];
    let mean = [0.485_f32, 0.456_f32, 0.406_f32];
    let std = [0.229_f32, 0.224_f32, 0.225_f32];

    for (i, px) in rgb320.pixels().enumerate() {
        input_buf[i] = ((px[0] as f32 / 255.0) - mean[0]) / std[0];
        input_buf[plane + i] = ((px[1] as f32 / 255.0) - mean[1]) / std[1];
        input_buf[plane * 2 + i] = ((px[2] as f32 / 255.0) - mean[2]) / std[2];
    }

    let tensor = Tensor::from_shape(&[1, 3, U2NETP_INPUT_SIZE, U2NETP_INPUT_SIZE], &input_buf)
        .map_err(|e| format!("Failed to prepare u2netp input tensor: {e}"))?;
    let outputs = plan
        .run(tvec!(tensor.into()))
        .map_err(|e| format!("u2netp inference failed: {e}"))?;
    let raw_mask = outputs[0]
        .try_as_plain_ram()
        .and_then(|t| t.as_slice::<f32>())
        .map_err(|e| format!("Unexpected u2netp output tensor type: {e}"))?;

    let matte320 = normalize_saliency_matte(raw_mask, plane);
    let mut matte_rgb_raw = vec![0u8; plane * 3];
    for (i, &a) in matte320.iter().enumerate() {
        matte_rgb_raw[i * 3] = a;
        matte_rgb_raw[i * 3 + 1] = a;
        matte_rgb_raw[i * 3 + 2] = a;
    }
    let matte_rgb_img = RgbImage::from_raw(
        U2NETP_INPUT_SIZE as u32,
        U2NETP_INPUT_SIZE as u32,
        matte_rgb_raw,
    )
    .ok_or_else(|| "Failed to build saliency matte image".to_string())?;
    let upscaled_matte = resize_to_exact(&DynamicImage::ImageRgb8(matte_rgb_img), orig_w, orig_h)?;
    let matte_full = upscaled_matte.to_rgb8();

    let solid = bg_mode.trim().eq_ignore_ascii_case("solid");
    let bg_rgb = parse_hex_rgb(bg_color);
    let src_rgba = orig_img.to_rgba8();
    let mut out_rgba = RgbaImage::new(orig_w, orig_h);

    for (idx, (src_px, out_px)) in src_rgba.pixels().zip(out_rgba.pixels_mut()).enumerate() {
        let mask_a = matte_full.as_raw()[idx * 3] as u16;
        let combined_a = (src_px[3] as u16 * mask_a) / 255;
        if solid {
            let inv = 255 - combined_a;
            let r = ((src_px[0] as u16 * combined_a + bg_rgb[0] as u16 * inv) / 255) as u8;
            let g = ((src_px[1] as u16 * combined_a + bg_rgb[1] as u16 * inv) / 255) as u8;
            let b = ((src_px[2] as u16 * combined_a + bg_rgb[2] as u16 * inv) / 255) as u8;
            *out_px = Rgba([r, g, b, 255]);
        } else {
            *out_px = Rgba([src_px[0], src_px[1], src_px[2], combined_a as u8]);
        }
    }

    let result_img = DynamicImage::ImageRgba8(out_rgba);
    let encoded = encode_ai_output(&result_img, format, quality, bg_rgb)?;
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create output dir {}: {e}", parent.display()))?;
        }
    }
    write_bytes_atomic_raw(output_path, &encoded)?;

    Ok(AiImageResult {
        input_path: input_path.to_string_lossy().to_string(),
        output_path: output_path.to_string_lossy().to_string(),
        model_id: spec.id.to_string(),
        width: orig_w,
        height: orig_h,
        original_size: orig_size,
        file_size: encoded.len() as u64,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

pub fn upscale_image(
    app: Option<&tauri::AppHandle>,
    cache: &AiModelCache,
    input_path: &Path,
    output_path: &Path,
    scale: u8,
    format: &str,
    quality: u8,
) -> Result<AiImageResult, String> {
    let started = Instant::now();
    let spec = find_model_spec("realesrgan-x4v3")?;
    let model_path = model_path_for(spec)?;

    let (orig_img, orig_size) = decode_raster_srgb(input_path)?;
    let (w, h) = orig_img.dimensions();
    if w > MAX_UPSCALE_DIM
        || h > MAX_UPSCALE_DIM
        || (u64::from(w) * u64::from(h)) > MAX_UPSCALE_PIXELS
    {
        return Err(format!(
            "CPU AI Upscale supports inputs up to {MAX_UPSCALE_DIM}px / 2.5MP (got {w}×{h}). Resize input smaller first."
        ));
    }

    let plan = cache.get_or_load(spec.id, &model_path, [1, 3, ESRGAN_TILE, ESRGAN_TILE])?;

    let w_usize = w as usize;
    let h_usize = h as usize;
    let has_alpha = orig_img.color().has_alpha();
    let src_rgb = orig_img.to_rgb8();
    let src_raw = src_rgb.as_raw();

    let xs = compute_tile_starts(w_usize, ESRGAN_TILE, ESRGAN_STEP);
    let ys = compute_tile_starts(h_usize, ESRGAN_TILE, ESRGAN_STEP);
    let total_tiles = xs.len() * ys.len();

    let out_w4 = w_usize * ESRGAN_OUT_SCALE;
    let out_h4 = h_usize * ESRGAN_OUT_SCALE;
    let mut out_rgb = vec![0u8; out_w4 * out_h4 * 3];

    let tile_plane = ESRGAN_TILE * ESRGAN_TILE;
    let mut tile_in = vec![0.0f32; 3 * tile_plane];
    let out_tile_dim = ESRGAN_TILE * ESRGAN_OUT_SCALE;
    let out_tile_plane = out_tile_dim * out_tile_dim;

    let mut done_tiles = 0usize;
    for (ty_idx, &ty) in ys.iter().enumerate() {
        let valid_top = if ty_idx == 0 { 0 } else { ESRGAN_OVERLAP };
        let valid_bottom = if ty_idx + 1 == ys.len() {
            (h_usize - ty).min(ESRGAN_TILE)
        } else {
            ESRGAN_TILE - ESRGAN_OVERLAP
        };

        for (tx_idx, &tx) in xs.iter().enumerate() {
            let valid_left = if tx_idx == 0 { 0 } else { ESRGAN_OVERLAP };
            let valid_right = if tx_idx + 1 == xs.len() {
                (w_usize - tx).min(ESRGAN_TILE)
            } else {
                ESRGAN_TILE - ESRGAN_OVERLAP
            };

            for ly in 0..ESRGAN_TILE {
                let sy = (ty + ly).min(h_usize - 1);
                for lx in 0..ESRGAN_TILE {
                    let sx = (tx + lx).min(w_usize - 1);
                    let src_idx = (sy * w_usize + sx) * 3;
                    let dst_idx = ly * ESRGAN_TILE + lx;
                    tile_in[dst_idx] = src_raw[src_idx] as f32 / 255.0;
                    tile_in[tile_plane + dst_idx] = src_raw[src_idx + 1] as f32 / 255.0;
                    tile_in[tile_plane * 2 + dst_idx] = src_raw[src_idx + 2] as f32 / 255.0;
                }
            }

            let tensor = Tensor::from_shape(&[1, 3, ESRGAN_TILE, ESRGAN_TILE], &tile_in)
                .map_err(|e| format!("Failed to prepare Real-ESRGAN tile tensor: {e}"))?;
            let outputs = plan
                .run(tvec!(tensor.into()))
                .map_err(|e| format!("Real-ESRGAN inference failed: {e}"))?;
            let out_slice = outputs[0]
                .try_as_plain_ram()
                .and_then(|t| t.as_slice::<f32>())
                .map_err(|e| format!("Unexpected Real-ESRGAN output tensor type: {e}"))?;

            let oy_start = valid_top * ESRGAN_OUT_SCALE;
            let oy_end =
                (valid_bottom * ESRGAN_OUT_SCALE).min(out_h4.saturating_sub(ty * ESRGAN_OUT_SCALE));
            let ox_start = valid_left * ESRGAN_OUT_SCALE;
            let ox_end =
                (valid_right * ESRGAN_OUT_SCALE).min(out_w4.saturating_sub(tx * ESRGAN_OUT_SCALE));

            for oy in oy_start..oy_end {
                let dst_y = ty * ESRGAN_OUT_SCALE + oy;
                for ox in ox_start..ox_end {
                    let dst_x = tx * ESRGAN_OUT_SCALE + ox;
                    let ti = oy * out_tile_dim + ox;
                    let di = (dst_y * out_w4 + dst_x) * 3;
                    out_rgb[di] = (out_slice[ti].clamp(0.0, 1.0) * 255.0).round() as u8;
                    out_rgb[di + 1] =
                        (out_slice[out_tile_plane + ti].clamp(0.0, 1.0) * 255.0).round() as u8;
                    out_rgb[di + 2] =
                        (out_slice[out_tile_plane * 2 + ti].clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }

            done_tiles += 1;
            if let Some(handle) = app {
                let percent = ((done_tiles * 100) / total_tiles.max(1)).min(100) as u8;
                let _ = handle.emit(
                    "ai-task-progress",
                    AiTaskProgress {
                        task: "upscale".to_string(),
                        current: done_tiles,
                        total: total_tiles,
                        percent,
                    },
                );
            }
        }
    }

    let upscaled_rgb = RgbImage::from_raw(out_w4 as u32, out_h4 as u32, out_rgb)
        .ok_or_else(|| "Failed to rebuild 4x upscaled RGB buffer".to_string())?;
    let mut final_img = if has_alpha {
        let resized_alpha = resize_to_exact(&orig_img, out_w4 as u32, out_h4 as u32)?.to_rgba8();
        let mut rgba = RgbaImage::new(out_w4 as u32, out_h4 as u32);
        for ((rgb_px, a_px), dst_px) in upscaled_rgb
            .pixels()
            .zip(resized_alpha.pixels())
            .zip(rgba.pixels_mut())
        {
            *dst_px = Rgba([rgb_px[0], rgb_px[1], rgb_px[2], a_px[3]]);
        }
        DynamicImage::ImageRgba8(rgba)
    } else {
        DynamicImage::ImageRgb8(upscaled_rgb)
    };

    if scale == 2 {
        final_img = resize_to_exact(&final_img, w * 2, h * 2)?;
    }

    let (final_w, final_h) = final_img.dimensions();
    let encoded = encode_ai_output(&final_img, format, quality, [255, 255, 255])?;
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create output dir {}: {e}", parent.display()))?;
        }
    }
    write_bytes_atomic_raw(output_path, &encoded)?;

    Ok(AiImageResult {
        input_path: input_path.to_string_lossy().to_string(),
        output_path: output_path.to_string_lossy().to_string(),
        model_id: spec.id.to_string(),
        width: final_w,
        height: final_h,
        original_size: orig_size,
        file_size: encoded.len() as u64,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_registry_lookup_matches_expected_ids() {
        assert_eq!(find_model_spec("u2netp").unwrap().filename, "u2netp.onnx");
        assert_eq!(
            find_model_spec("realesrgan-x4v3").unwrap().license,
            "BSD-3-Clause"
        );
        assert!(find_model_spec("unknown").is_err());
    }

    #[test]
    fn tile_grid_covers_small_and_large_dimensions() {
        assert_eq!(compute_tile_starts(100, 128, 96), vec![0]);
        assert_eq!(compute_tile_starts(128, 128, 96), vec![0]);
        assert_eq!(compute_tile_starts(256, 128, 96), vec![0, 96, 128]);
    }

    #[test]
    fn normalize_saliency_scales_min_max_range() {
        let out = normalize_saliency_matte(&[-2.0, 0.0, 2.0, f32::NAN], 4);
        assert_eq!(out, vec![0, 128, 255, 0]);
    }

    /// The background removal model resizes this way, and older `tract` versions refuse to load it.
    #[test]
    fn runs_models_with_pytorch_half_pixel_resize() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/resize-pytorch-half-pixel.onnx");
        let plan = AiModelCache::new()
            .get_or_load("resize", &path, [1, 1, 2, 2])
            .unwrap();
        let input = Tensor::from_shape(&[1, 1, 2, 2], &[0.0f32, 1.0, 2.0, 3.0]).unwrap();
        let output = plan.run(tvec!(input.into())).unwrap();
        let row = &output[0]
            .try_as_plain_ram()
            .unwrap()
            .as_slice::<f32>()
            .unwrap()[..4];
        assert_eq!(row, [0.0, 0.25, 0.75, 1.0]);
    }
}
