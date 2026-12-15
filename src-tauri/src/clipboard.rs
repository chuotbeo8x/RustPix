use crate::color;
use crate::config::{self, AppConfig, OutputMode};
use crate::processor::{self, FileProcessResult};
use arboard::{Clipboard, ImageData};
use image::{DynamicImage, RgbaImage};
use std::borrow::Cow;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const CLIPBOARD_SUBDIR: &str = "rustpix_clipboard";
const MAX_CLIPBOARD_HISTORY_FILES: usize = 20;

fn prune_dir_to_latest(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, std::path::PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() {
                return None;
            }
            let mtime = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(UNIX_EPOCH);
            Some((mtime, p))
        })
        .collect();
    if files.len() <= keep {
        return;
    }
    files.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for (_, stale) in files.into_iter().skip(keep) {
        let _ = fs::remove_file(stale);
    }
}

/// Reads an image from the system clipboard (`Ctrl+V`), optimizes it through the full
/// RustPix pipeline, saves before/after copies under portable `rustpix_clipboard/` (pruning older entries > 20),
/// and writes the optimized image back onto the clipboard.
pub fn optimize_from_clipboard(options: &AppConfig) -> Result<FileProcessResult, String> {
    let mut clipboard =
        Clipboard::new().map_err(|e| format!("Không thể truy cập Clipboard: {e}"))?;
    let clip_img = clipboard
        .get_image()
        .map_err(|_| "Clipboard hiện không chứa dữ liệu ảnh hợp lệ.".to_string())?;

    let w = clip_img.width as u32;
    let h = clip_img.height as u32;
    if w == 0 || h == 0 {
        return Err("Ảnh trong Clipboard có kích thước không hợp lệ.".to_string());
    }

    let rgba = RgbaImage::from_raw(w, h, clip_img.bytes.into_owned())
        .ok_or_else(|| "Không thể giải mã pixel RGBA từ Clipboard.".to_string())?;
    let dyn_img = DynamicImage::ImageRgba8(rgba);

    let clip_dir = config::portable_app_dir()?.join(CLIPBOARD_SUBDIR);
    fs::create_dir_all(&clip_dir).map_err(|e| {
        format!(
            "Không thể tạo thư mục clipboard {}: {e}",
            clip_dir.display()
        )
    })?;

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let orig_path = clip_dir.join(format!("clip-{ts}-orig.png"));

    // Encode baseline lossless PNG so process_single_image preserves original size & Before preview
    let mut png_buf = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_buf, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG clipboard header error: {e}"))?;
        writer
            .write_image_data(dyn_img.to_rgba8().as_raw())
            .map_err(|e| format!("PNG clipboard data error: {e}"))?;
    }
    fs::write(&orig_path, &png_buf).map_err(|e| format!("Không thể lưu ảnh tạm Clipboard: {e}"))?;

    // Keep original PNG intact for Before/After comparison while writing compressed file into rustpix_output/
    let mut clip_cfg = options.sanitized();
    clip_cfg.output_mode = OutputMode::Sibling;
    clip_cfg.overwrite_original = false;
    clip_cfg.output_dir = None;

    let mut result = processor::process_single_image(&orig_path, &clip_cfg);
    if result.status == "error" || result.output_path.is_empty() {
        return Err(result
            .error
            .unwrap_or_else(|| "Tối ưu ảnh Clipboard thất bại.".to_string()));
    }

    let out_ext = Path::new(&result.output_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");
    result.file_name = format!("clipboard-{ts}.{out_ext}");

    copy_file_image_to_clipboard(Path::new(&result.output_path))?;
    prune_dir_to_latest(&clip_dir, MAX_CLIPBOARD_HISTORY_FILES);
    prune_dir_to_latest(
        &clip_dir.join(processor::OUTPUT_SUBDIR),
        MAX_CLIPBOARD_HISTORY_FILES,
    );
    Ok(result)
}

/// Decodes any supported output image file (including AVIF/HEIC/WebP/PNG/JPEG) with bounded limits
/// and copies its RGBA pixels into the system clipboard.
pub fn copy_file_image_to_clipboard(path: &Path) -> Result<(), String> {
    let bytes =
        fs::read(path).map_err(|e| format!("Không thể đọc ảnh để copy vào Clipboard: {e}"))?;
    let (decoded, _) = color::decode_with_metadata(&bytes)
        .map_err(|e| format!("Không thể giải mã ảnh để copy vào Clipboard: {e}"))?;
    let img = decoded.to_rgba8();
    let w = img.width() as usize;
    let h = img.height() as usize;

    let mut clipboard =
        Clipboard::new().map_err(|e| format!("Không thể truy cập Clipboard: {e}"))?;
    clipboard
        .set_image(ImageData {
            width: w,
            height: h,
            bytes: Cow::Owned(img.into_raw()),
        })
        .map_err(|e| format!("Không thể ghi ảnh vào Clipboard: {e}"))?;

    Ok(())
}
