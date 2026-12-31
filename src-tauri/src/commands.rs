use crate::ai::{self, AiImageResult, AiModelCache, AiModelStatus};
use crate::api::{ApiManager, ApiStatus};
use crate::clipboard;
use crate::config::{
    default_dedicated_output_dir, effective_dedicated_output_dir, generate_api_token,
    load_or_init_config, portable_app_dir, record_usage_stats, reset_usage_stats_on_disk,
    save_config_preserving_stats, AppConfig, HttpApiConfig, OutputMode, UsageStats,
    WatchFolderConfig,
};
use crate::doc_crop::{
    self, DocCache, DocCrop, DocExportOptions, DocLook, DocSavedFile, DocSource,
};
use crate::favicon::{self, FaviconBundleResult};
use crate::processor::{
    build_comparison_preview, build_live_comparison_preview, bytes_to_data_url,
    collect_scanned_images, file_to_data_url, inspect_image_metadata as inspect_meta_impl,
    optimize_bytes_in_memory, process_single_image_with_allocator, ComparisonPreview,
    FileProcessResult, ImageMetadataInfo, LiveComparisonPreview, OutputPathAllocator, PreviewCache,
    ScannedImageItem,
};
use crate::shell_ext;
use crate::svg_clean::{self, SvgCleanOptions, SvgCleanResult, SvgScanResult};
use crate::tools::{
    self, CollageResult, ColorPaletteResult, PdfBundleResult, SocialKitResult, StripMetadataResult,
    WebEmbedResult,
};
use crate::update::{self, UpdateCheck, UpdateError, UpdateErrorCode, UpdateManager};
use crate::watcher::{WatchManager, WatchStatus};
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

/// Startup paths supplied via Windows Explorer context menu (`--gui-optimize`).
pub struct StartupPaths(pub Mutex<Vec<String>>);

/// Shared cancellation & exclusive run guard for active batch optimization runs.
pub struct CancelManager {
    pub cancelled: Arc<AtomicBool>,
    pub running: Arc<AtomicBool>,
}

impl CancelManager {
    pub fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            running: Arc::new(AtomicBool::new(false)),
        }
    }
}

/// Tracks whether an in-app fullscreen lightbox/modal overlay is currently open so
/// the first window `[X]` click dismisses the overlay instead of exiting/hiding the app.
pub struct OverlayState {
    open: AtomicBool,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self::new()
    }
}

impl OverlayState {
    pub fn new() -> Self {
        Self {
            open: AtomicBool::new(false),
        }
    }

    pub fn set_open(&self, open: bool) {
        self.open.store(open, Ordering::Release);
    }

    pub fn take_open(&self) -> bool {
        self.open.swap(false, Ordering::AcqRel)
    }
}

#[tauri::command]
pub fn set_overlay_open(open: bool, state: tauri::State<'_, OverlayState>) {
    state.set_open(open);
}

struct BatchRunGuard(Arc<AtomicBool>);

impl Drop for BatchRunGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ConfigResponse {
    pub config: AppConfig,
    pub config_path: String,
    pub default_output_dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OptimizationStartedEvent {
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct OptimizationProgressEvent {
    pub completed: usize,
    pub total: usize,
    pub result: FileProcessResult,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchSummary {
    pub total_files: usize,
    pub succeeded: usize,
    pub kept_original: usize,
    pub failed: usize,
    pub cancelled: bool,
    pub total_original_size: u64,
    pub total_new_size: u64,
    pub total_saved_bytes: i64,
    pub total_saved_percent: f64,
    pub elapsed_ms: u128,
}

#[tauri::command]
pub fn get_config() -> Result<ConfigResponse, String> {
    let (config, path) = load_or_init_config()?;
    Ok(ConfigResponse {
        config,
        config_path: path.to_string_lossy().to_string(),
        default_output_dir: default_dedicated_output_dir().to_string_lossy().to_string(),
    })
}

#[tauri::command]
pub fn save_config(
    watch_state: tauri::State<'_, WatchManager>,
    api_state: tauri::State<'_, ApiManager>,
    config: AppConfig,
) -> Result<String, String> {
    let saved = save_config_preserving_stats(&config)?;
    watch_state.update_live_config(saved.clone());
    api_state.update_live_config(saved.clone());
    Ok(crate::config::portable_config_path()?
        .to_string_lossy()
        .to_string())
}

#[tauri::command]
pub async fn pick_files(
    app: tauri::AppHandle,
    title: Option<String>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dialog_title = title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Select images to optimize")
            .to_string();
        let picked = app
            .dialog()
            .file()
            .set_title(&dialog_title)
            .add_filter(
                "Images",
                &[
                    "jpg", "jpeg", "png", "webp", "avif", "heic", "heif", "bmp", "tiff", "tif",
                    "gif", "svg",
                ],
            )
            .blocking_pick_files();

        let paths = picked
            .unwrap_or_default()
            .into_iter()
            .filter_map(|fp| fp.into_path().ok())
            .map(|p| p.to_string_lossy().to_string())
            .collect();

        Ok(paths)
    })
    .await
    .map_err(|e| format!("Dialog task failed: {e}"))?
}

#[tauri::command]
pub async fn pick_svg_files(
    app: tauri::AppHandle,
    title: Option<String>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title(title.as_deref().unwrap_or("Select SVG files"))
            .add_filter("SVG", &["svg"])
            .blocking_pick_files();
        Ok(picked
            .unwrap_or_default()
            .into_iter()
            .filter_map(|fp| fp.into_path().ok())
            .map(|p| p.to_string_lossy().to_string())
            .collect())
    })
    .await
    .map_err(|e| format!("Dialog task failed: {e}"))?
}

#[tauri::command]
pub async fn svg_scan_files(paths: Vec<String>) -> Result<SvgScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(svg_clean::scan_svg_files(&paths)))
        .await
        .map_err(|e| format!("SVG scan task failed: {e}"))?
}

/// Cleans one file from disk (`input_path`) or one pasted document (`code`).
#[tauri::command]
pub async fn svg_clean(
    input_path: Option<String>,
    code: Option<String>,
    options: SvgCleanOptions,
) -> Result<SvgCleanResult, String> {
    tauri::async_runtime::spawn_blocking(move || match (input_path, code) {
        (Some(path), _) => svg_clean::clean_svg_file(&PathBuf::from(path), &options),
        (None, Some(code)) => svg_clean::clean_svg(&code, &options),
        (None, None) => Err("No SVG was provided".to_string()),
    })
    .await
    .map_err(|e| format!("SVG clean task failed: {e}"))?
}

#[tauri::command]
pub async fn svg_save_clean(
    svg: String,
    file_name: String,
    input_path: Option<String>,
    output_dir: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        svg_clean::save_clean_svg(
            &svg,
            &file_name,
            input_path.as_deref().map(Path::new),
            output_dir.as_deref().map(Path::new),
        )
        .map(|path| path.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| format!("SVG save task failed: {e}"))?
}

#[tauri::command]
pub async fn doc_scan_images(paths: Vec<String>) -> Result<Vec<ScannedImageItem>, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(doc_crop::scan_images(&paths)))
        .await
        .map_err(|e| format!("Document scan task failed: {e}"))?
}

/// Opens a photo and returns a smaller copy to show and to look for documents in.
#[tauri::command]
pub async fn doc_load(app: tauri::AppHandle, input_path: String) -> Result<DocSource, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<DocCache>().load(&PathBuf::from(input_path))
    })
    .await
    .map_err(|e| format!("Document load task failed: {e}"))?
}

#[tauri::command]
pub async fn doc_preview(
    app: tauri::AppHandle,
    crop: DocCrop,
    look: DocLook,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<DocCache>().preview(&crop, &look))
        .await
        .map_err(|e| format!("Document preview task failed: {e}"))?
}

#[tauri::command]
pub async fn doc_save(
    crop: DocCrop,
    look: DocLook,
    options: DocExportOptions,
) -> Result<DocSavedFile, String> {
    tauri::async_runtime::spawn_blocking(move || doc_crop::save_one(&crop, &look, &options))
        .await
        .map_err(|e| format!("Document save task failed: {e}"))?
}

/// Saves all crops as the pages of one PDF. Emits `doc-pdf-page` after each page.
#[tauri::command]
pub async fn doc_save_pdf(
    app: tauri::AppHandle,
    crops: Vec<DocCrop>,
    look: DocLook,
    options: DocExportOptions,
) -> Result<DocSavedFile, String> {
    tauri::async_runtime::spawn_blocking(move || {
        doc_crop::save_pdf(&crops, &look, &options, |done| {
            let _ = app.emit("doc-pdf-page", done);
        })
    })
    .await
    .map_err(|e| format!("Document PDF task failed: {e}"))?
}

#[tauri::command]
pub async fn pick_folder(
    app: tauri::AppHandle,
    title: Option<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dialog_title = title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Select image folder")
            .to_string();
        let picked = app
            .dialog()
            .file()
            .set_title(&dialog_title)
            .blocking_pick_folder();

        let path = picked
            .and_then(|fp| fp.into_path().ok())
            .map(|p| p.to_string_lossy().to_string());

        Ok(path)
    })
    .await
    .map_err(|e| format!("Folder dialog task failed: {e}"))?
}

#[tauri::command]
pub async fn pick_watermark_image(
    app: tauri::AppHandle,
    title: Option<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dialog_title = title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Select watermark logo image")
            .to_string();
        let picked = app
            .dialog()
            .file()
            .set_title(&dialog_title)
            .add_filter("Images", &["png", "webp", "jpg", "jpeg"])
            .blocking_pick_file();

        let path = picked
            .and_then(|fp| fp.into_path().ok())
            .map(|p| p.to_string_lossy().to_string());

        Ok(path)
    })
    .await
    .map_err(|e| format!("Watermark dialog task failed: {e}"))?
}

#[tauri::command]
pub async fn save_text_file(
    app: tauri::AppHandle,
    default_name: String,
    content: String,
    title: Option<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dialog_title = title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Save JSON file")
            .to_string();
        let mut builder = app.dialog().file().set_title(&dialog_title);
        if !default_name.trim().is_empty() {
            builder = builder.set_file_name(default_name.trim());
        }
        builder = builder.add_filter("JSON", &["json"]);
        let picked = builder.blocking_save_file();
        let Some(fp) = picked else {
            return Ok(None);
        };
        let path = fp
            .into_path()
            .map_err(|e| format!("Invalid target path: {e}"))?;
        std::fs::write(&path, content.as_bytes())
            .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
        Ok(Some(path.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| format!("Save file dialog failed: {e}"))?
}

#[tauri::command]
pub async fn get_comparison_preview(
    input_path: String,
    output_path: String,
) -> Result<ComparisonPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        build_comparison_preview(&PathBuf::from(input_path), &PathBuf::from(output_path))
    })
    .await
    .map_err(|e| format!("Comparison preview task failed: {e}"))?
}

#[tauri::command]
pub async fn optimize_clipboard(
    app: tauri::AppHandle,
    options: AppConfig,
) -> Result<FileProcessResult, String> {
    let clean = options.sanitized();
    tauri::async_runtime::spawn_blocking(move || {
        let res = clipboard::optimize_from_clipboard(&clean)?;
        let saved = res.saved_bytes.max(0) as u64;
        let updated_stats = record_usage_stats(1, res.original_size, saved);
        let _ = app.emit("stats-updated", updated_stats);
        Ok(res)
    })
    .await
    .map_err(|e| format!("Clipboard task failed: {e}"))?
}

#[tauri::command]
pub async fn copy_image_to_clipboard(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        clipboard::copy_file_image_to_clipboard(&PathBuf::from(path))
    })
    .await
    .map_err(|e| format!("Copy clipboard task failed: {e}"))?
}

#[tauri::command]
pub fn get_watch_status(state: tauri::State<'_, WatchManager>) -> WatchStatus {
    state.status()
}

#[tauri::command]
pub fn configure_watch_folder(
    app: tauri::AppHandle,
    watch_state: tauri::State<'_, WatchManager>,
    api_state: tauri::State<'_, ApiManager>,
    watch: WatchFolderConfig,
    mut options: AppConfig,
) -> Result<WatchStatus, String> {
    options.watch_folder = watch.sanitized();
    let saved = save_config_preserving_stats(&options)?;
    api_state.update_live_config(saved.clone());
    watch_state.start_or_update(app, saved.watch_folder.clone(), saved)
}

#[tauri::command]
pub fn get_api_status(state: tauri::State<'_, ApiManager>) -> ApiStatus {
    state.status()
}

#[tauri::command]
pub fn configure_http_api(
    app: tauri::AppHandle,
    watch_state: tauri::State<'_, WatchManager>,
    api_state: tauri::State<'_, ApiManager>,
    api: HttpApiConfig,
    mut options: AppConfig,
) -> Result<ApiStatus, String> {
    options.http_api = api.sanitized();
    let saved = save_config_preserving_stats(&options)?;
    watch_state.update_live_config(saved.clone());
    api_state.start_or_update(Some(app), saved.http_api.clone(), saved)
}

#[tauri::command]
pub fn regenerate_api_token(
    app: tauri::AppHandle,
    watch_state: tauri::State<'_, WatchManager>,
    api_state: tauri::State<'_, ApiManager>,
) -> Result<String, String> {
    let (mut cfg, _) = load_or_init_config()?;
    cfg.http_api.api_token = generate_api_token();
    let saved = save_config_preserving_stats(&cfg)?;
    let new_token = saved.http_api.api_token.clone();
    watch_state.update_live_config(saved.clone());
    if api_state.status().active {
        api_state.start_or_update(Some(app), saved.http_api.clone(), saved)?;
    } else {
        api_state.update_live_config(saved);
    }
    Ok(new_token)
}

#[tauri::command]
pub fn update_tray_language(app: tauri::AppHandle, lang: String) -> Result<(), String> {
    let menu = crate::build_tray_menu(&app, &lang)
        .map_err(|e| format!("Failed to build tray menu: {e}"))?;
    if let Some(tray) = app.tray_by_id("main-tray") {
        tray.set_menu(Some(menu))
            .map_err(|e| format!("Failed to update tray menu: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub fn cancel_optimization(state: tauri::State<'_, CancelManager>) {
    state.cancelled.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(format!("Đường dẫn không tồn tại: {path}"));
    }

    let is_dir = p.is_dir();

    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("explorer");
        if is_dir {
            cmd.arg(&path);
        } else {
            cmd.args(["/select,", &path]);
        }
        cmd.spawn()
            .map_err(|e| format!("Không thể mở Explorer: {e}"))?;
    }

    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if is_dir {
            cmd.arg(&path);
        } else {
            cmd.args(["-R", &path]);
        }
        cmd.spawn()
            .map_err(|e| format!("Không thể mở Finder: {e}"))?;
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let dir = if is_dir {
            p.as_path()
        } else {
            p.parent().unwrap_or_else(|| std::path::Path::new("."))
        };
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| format!("Không thể mở thư mục: {e}"))?;
    }

    Ok(())
}

#[tauri::command]
pub fn open_portable_dir() -> Result<(), String> {
    let dir = portable_app_dir()?;
    reveal_in_explorer(dir.to_string_lossy().to_string())
}

#[tauri::command]
pub fn reset_config(
    app: tauri::AppHandle,
    watch_state: tauri::State<'_, WatchManager>,
    api_state: tauri::State<'_, ApiManager>,
) -> Result<ConfigResponse, String> {
    watch_state.stop(Some(&app));
    api_state.stop(Some(&app));

    let mut default_cfg = AppConfig::default();
    // Generate a fresh token only if none exists on disk, preserving stats
    default_cfg.http_api.api_token.clear();
    let saved = save_config_preserving_stats(&default_cfg)?;
    watch_state.update_live_config(saved.clone());
    api_state.update_live_config(saved.clone());

    let path = crate::config::portable_config_path()?;
    Ok(ConfigResponse {
        config: saved,
        config_path: path.to_string_lossy().to_string(),
        default_output_dir: default_dedicated_output_dir().to_string_lossy().to_string(),
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct LivePreviewResponse {
    pub after_data_url: String,
    pub original_size: u64,
    pub new_size: u64,
    pub saved_percent: f64,
    pub output_format: String,
    pub used_quality: u8,
    pub width: u32,
    pub height: u32,
}

#[tauri::command]
pub fn take_startup_paths(state: tauri::State<'_, StartupPaths>) -> Vec<String> {
    if let Ok(mut guard) = state.0.lock() {
        std::mem::take(&mut *guard)
    } else {
        Vec::new()
    }
}

#[tauri::command]
pub async fn scan_input_paths(
    paths: Vec<String>,
    options: AppConfig,
) -> Result<Vec<ScannedImageItem>, String> {
    let clean = options.sanitized();
    tauri::async_runtime::spawn_blocking(move || {
        let exclude_dir = if clean.output_mode == OutputMode::Dedicated {
            Some(effective_dedicated_output_dir(&clean))
        } else {
            None
        };
        Ok(collect_scanned_images(&paths, exclude_dir.as_deref()))
    })
    .await
    .map_err(|e| format!("Scan task failed: {e}"))?
}

#[tauri::command]
pub async fn preview_live_comparison(
    app: tauri::AppHandle,
    input_path: String,
    options: AppConfig,
    include_full_images: Option<bool>,
) -> Result<LiveComparisonPreview, String> {
    let include_full = include_full_images.unwrap_or(true);
    tauri::async_runtime::spawn_blocking(move || {
        let cache = app.state::<PreviewCache>();
        build_live_comparison_preview(&PathBuf::from(input_path), &options, &cache, include_full)
    })
    .await
    .map_err(|e| format!("Live comparison preview failed: {e}"))?
}

#[tauri::command]
pub async fn preview_live_optimize(
    input_path: String,
    options: AppConfig,
) -> Result<LivePreviewResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let p = PathBuf::from(&input_path);
        let raw =
            std::fs::read(&p).map_err(|e| format!("Không thể đọc ảnh {}: {e}", p.display()))?;
        let res = optimize_bytes_in_memory(&raw, Some(&p), &options)?;
        let data_url = bytes_to_data_url(&res.bytes, &res.mime_type);
        Ok(LivePreviewResponse {
            after_data_url: data_url,
            original_size: res.original_size,
            new_size: res.new_size,
            saved_percent: res.saved_percent,
            output_format: res.output_format,
            used_quality: res.used_quality,
            width: res.width,
            height: res.height,
        })
    })
    .await
    .map_err(|e| format!("Live preview task failed: {e}"))?
}

#[tauri::command]
pub async fn get_file_base64_data_uri(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || file_to_data_url(&PathBuf::from(path)))
        .await
        .map_err(|e| format!("Base64 encode task failed: {e}"))?
}

#[tauri::command]
pub async fn inspect_image_metadata(path: String) -> Result<ImageMetadataInfo, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_meta_impl(&PathBuf::from(path)))
        .await
        .map_err(|e| format!("Metadata inspect task failed: {e}"))?
}

#[tauri::command]
pub async fn generate_favicon_bundle(
    input_path: String,
    output_dir: Option<String>,
    app_name: Option<String>,
    theme_color: Option<String>,
) -> Result<FaviconBundleResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let out_pb = output_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        favicon::generate_favicon_bundle_with_options(
            &PathBuf::from(input_path),
            out_pb.as_deref(),
            app_name.as_deref(),
            theme_color.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Favicon generation task failed: {e}"))?
}

#[tauri::command]
pub async fn strip_metadata_lossless(
    input_path: String,
    output_path: Option<String>,
    overwrite: Option<bool>,
) -> Result<StripMetadataResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let out_pb = output_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        tools::strip_metadata_lossless(
            &PathBuf::from(input_path),
            out_pb.as_deref(),
            overwrite.unwrap_or(false),
        )
    })
    .await
    .map_err(|e| format!("Lossless metadata strip task failed: {e}"))?
}

#[tauri::command]
pub async fn extract_color_palette(
    input_path: String,
    max_colors: Option<u8>,
) -> Result<ColorPaletteResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        tools::extract_color_palette(&PathBuf::from(input_path), max_colors.unwrap_or(6))
    })
    .await
    .map_err(|e| format!("Palette extraction task failed: {e}"))?
}

#[tauri::command]
pub async fn images_to_pdf(
    app: tauri::AppHandle,
    input_paths: Vec<String>,
    output_path: Option<String>,
    page_mode: Option<String>,
    quality: Option<u8>,
    title: Option<String>,
) -> Result<Option<PdfBundleResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let explicit_out = output_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let target_path = if let Some(pb) = explicit_out {
            pb
        } else {
            let dialog_title = title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Save PDF document");
            let Some(fp) = app
                .dialog()
                .file()
                .set_title(dialog_title)
                .set_file_name("rustpix-bundle.pdf")
                .add_filter("PDF", &["pdf"])
                .blocking_save_file()
            else {
                return Ok(None);
            };
            fp.into_path()
                .map_err(|e| format!("Invalid PDF save path: {e}"))?
        };

        let inputs: Vec<PathBuf> = input_paths.into_iter().map(PathBuf::from).collect();
        let res = tools::images_to_pdf(
            &inputs,
            &target_path,
            page_mode.as_deref().unwrap_or("auto"),
            quality.unwrap_or(85),
        )?;
        Ok(Some(res))
    })
    .await
    .map_err(|e| format!("PDF generation task failed: {e}"))?
}

#[tauri::command]
pub async fn generate_web_embed(
    input_path: String,
    format: Option<String>,
    quality: Option<u8>,
    max_width: Option<u32>,
) -> Result<WebEmbedResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        tools::generate_web_embed(
            &PathBuf::from(input_path),
            format.as_deref().unwrap_or("webp"),
            quality.unwrap_or(82),
            max_width,
        )
    })
    .await
    .map_err(|e| format!("Web embed task failed: {e}"))?
}

#[tauri::command]
pub async fn generate_social_kit(
    input_path: String,
    output_dir: Option<String>,
    format: Option<String>,
    quality: Option<u8>,
) -> Result<SocialKitResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let out_pb = output_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        tools::generate_social_kit(
            &PathBuf::from(input_path),
            out_pb.as_deref(),
            format.as_deref().unwrap_or("webp"),
            quality.unwrap_or(85),
        )
    })
    .await
    .map_err(|e| format!("Social kit task failed: {e}"))?
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn create_image_collage(
    app: tauri::AppHandle,
    input_paths: Vec<String>,
    output_path: Option<String>,
    layout: Option<String>,
    columns: Option<u32>,
    gap_px: Option<u32>,
    bg_color: Option<String>,
    cell_size: Option<u32>,
    format: Option<String>,
    quality: Option<u8>,
    title: Option<String>,
) -> Result<Option<CollageResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fmt = format.unwrap_or_else(|| "png".to_string());
        let ext = match fmt.trim().to_ascii_lowercase().as_str() {
            "jpeg" | "jpg" => "jpg",
            "webp" => "webp",
            _ => "png",
        };
        let explicit_out = output_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);

        let target_path = if let Some(pb) = explicit_out {
            pb
        } else {
            let dialog_title = title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Save collage image");
            let Some(fp) = app
                .dialog()
                .file()
                .set_title(dialog_title)
                .set_file_name(format!("rustpix-collage.{ext}"))
                .add_filter("Image", &[ext])
                .blocking_save_file()
            else {
                return Ok(None);
            };
            fp.into_path()
                .map_err(|e| format!("Invalid collage save path: {e}"))?
        };

        let inputs: Vec<PathBuf> = input_paths.into_iter().map(PathBuf::from).collect();
        let res = tools::create_image_collage(
            &inputs,
            &target_path,
            layout.as_deref().unwrap_or("grid"),
            columns.unwrap_or(3),
            gap_px.unwrap_or(16),
            bg_color.as_deref().unwrap_or("#FFFFFF"),
            cell_size.unwrap_or(512),
            &fmt,
            quality.unwrap_or(88),
        )?;
        Ok(Some(res))
    })
    .await
    .map_err(|e| format!("Collage creation task failed: {e}"))?
}

#[tauri::command]
pub async fn get_ai_models_status() -> Result<Vec<AiModelStatus>, String> {
    tauri::async_runtime::spawn_blocking(ai::get_models_status)
        .await
        .map_err(|e| format!("AI models status task failed: {e}"))?
}

#[tauri::command]
pub async fn download_ai_model(
    app: tauri::AppHandle,
    model_id: String,
) -> Result<AiModelStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cache = app.state::<AiModelCache>();
        ai::download_model(Some(&app), &cache, &model_id)
    })
    .await
    .map_err(|e| format!("AI model download task failed: {e}"))?
}

#[tauri::command]
pub async fn import_ai_model(
    app: tauri::AppHandle,
    model_id: String,
    source_path: Option<String>,
    title: Option<String>,
) -> Result<Option<AiModelStatus>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let explicit_src = source_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let picked_path = if let Some(pb) = explicit_src {
            pb
        } else {
            let dialog_title = title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Select ONNX AI model");
            let Some(fp) = app
                .dialog()
                .file()
                .set_title(dialog_title)
                .add_filter("ONNX Model", &["onnx"])
                .blocking_pick_file()
            else {
                return Ok(None);
            };
            fp.into_path()
                .map_err(|e| format!("Invalid ONNX model path: {e}"))?
        };
        let cache = app.state::<AiModelCache>();
        let status = ai::import_model_file(&cache, &model_id, &picked_path)?;
        Ok(Some(status))
    })
    .await
    .map_err(|e| format!("AI model import task failed: {e}"))?
}

#[tauri::command]
pub async fn delete_ai_model(
    app: tauri::AppHandle,
    model_id: String,
) -> Result<AiModelStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cache = app.state::<AiModelCache>();
        ai::delete_model(&cache, &model_id)
    })
    .await
    .map_err(|e| format!("AI model delete task failed: {e}"))?
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn ai_remove_background(
    app: tauri::AppHandle,
    input_path: String,
    output_path: Option<String>,
    bg_mode: Option<String>,
    bg_color: Option<String>,
    format: Option<String>,
    quality: Option<u8>,
    title: Option<String>,
) -> Result<Option<AiImageResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let fmt = format.unwrap_or_else(|| "png".to_string());
        let ext = match fmt.trim().to_ascii_lowercase().as_str() {
            "jpeg" | "jpg" => "jpg",
            "webp" => "webp",
            _ => "png",
        };
        let explicit_out = output_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let target_path = if let Some(pb) = explicit_out {
            pb
        } else {
            let src = PathBuf::from(&input_path);
            let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
            let dialog_title = title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Save background-removed image");
            let Some(fp) = app
                .dialog()
                .file()
                .set_title(dialog_title)
                .set_file_name(format!("{stem}-nobg.{ext}"))
                .add_filter("Image", &[ext])
                .blocking_save_file()
            else {
                return Ok(None);
            };
            fp.into_path()
                .map_err(|e| format!("Invalid save path: {e}"))?
        };
        let cache = app.state::<AiModelCache>();
        let res = ai::remove_background(
            &cache,
            &PathBuf::from(input_path),
            &target_path,
            bg_mode.as_deref().unwrap_or("transparent"),
            bg_color.as_deref().unwrap_or("#FFFFFF"),
            &fmt,
            quality.unwrap_or(92),
        )?;
        Ok(Some(res))
    })
    .await
    .map_err(|e| format!("AI background removal task failed: {e}"))?
}

#[tauri::command]
pub async fn ai_upscale_image(
    app: tauri::AppHandle,
    input_path: String,
    output_path: Option<String>,
    scale: Option<u8>,
    format: Option<String>,
    quality: Option<u8>,
    title: Option<String>,
) -> Result<Option<AiImageResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let sc = if scale == Some(2) { 2 } else { 4 };
        let fmt = format.unwrap_or_else(|| "png".to_string());
        let ext = match fmt.trim().to_ascii_lowercase().as_str() {
            "jpeg" | "jpg" => "jpg",
            "webp" => "webp",
            _ => "png",
        };
        let explicit_out = output_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let target_path = if let Some(pb) = explicit_out {
            pb
        } else {
            let src = PathBuf::from(&input_path);
            let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
            let dialog_title = title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Save AI upscaled image");
            let Some(fp) = app
                .dialog()
                .file()
                .set_title(dialog_title)
                .set_file_name(format!("{stem}-x{sc}.{ext}"))
                .add_filter("Image", &[ext])
                .blocking_save_file()
            else {
                return Ok(None);
            };
            fp.into_path()
                .map_err(|e| format!("Invalid save path: {e}"))?
        };
        let cache = app.state::<AiModelCache>();
        let res = ai::upscale_image(
            Some(&app),
            &cache,
            &PathBuf::from(input_path),
            &target_path,
            sc,
            &fmt,
            quality.unwrap_or(92),
        )?;
        Ok(Some(res))
    })
    .await
    .map_err(|e| format!("AI upscale task failed: {e}"))?
}

#[tauri::command]
pub fn get_context_menu_status() -> bool {
    shell_ext::is_context_menu_installed()
}

#[tauri::command]
pub fn set_context_menu_enabled(enabled: bool, label: Option<String>) -> Result<bool, String> {
    if enabled {
        shell_ext::install_context_menu_with_label(label.as_deref())?;
    } else {
        shell_ext::uninstall_context_menu()?;
    }
    Ok(shell_ext::is_context_menu_installed())
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Runs one update step off the main thread.
async fn run_update_step<T: Send + 'static>(
    step: impl FnOnce() -> Result<T, UpdateError> + Send + 'static,
) -> Result<T, UpdateError> {
    tauri::async_runtime::spawn_blocking(step)
        .await
        .map_err(|e| UpdateError::new(UpdateErrorCode::Failed, e))?
}

#[tauri::command]
pub async fn check_for_update(app: tauri::AppHandle) -> Result<UpdateCheck, UpdateError> {
    run_update_step(move || app.state::<UpdateManager>().check()).await
}

#[tauri::command]
pub async fn download_update(app: tauri::AppHandle) -> Result<(), UpdateError> {
    run_update_step(move || {
        app.state::<UpdateManager>().download(|progress| {
            let _ = app.emit("update-progress", progress);
        })
    })
    .await
}

#[tauri::command]
pub fn cancel_update(update_state: tauri::State<'_, UpdateManager>) {
    update_state.cancel();
}

/// Swaps in the downloaded version, then closes and reopens the app.
#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<(), UpdateError> {
    run_update_step(move || {
        let cancel_state = app.state::<CancelManager>();
        if cancel_state
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(UpdateError::new(
                UpdateErrorCode::Busy,
                "a batch is running",
            ));
        }
        // Released on failure. On success it stays held until the app closes.
        let run_guard = BatchRunGuard(Arc::clone(&cancel_state.running));
        app.state::<UpdateManager>().install()?;
        std::mem::forget(run_guard);

        app.state::<WatchManager>().stop(None);
        app.state::<ApiManager>().stop(None);
        let handle = app.clone();
        app.run_on_main_thread(move || {
            handle.cleanup_before_exit();
            // Images passed to the first start must not be queued again.
            let mut env = handle.env();
            env.args_os.truncate(1);
            tauri::process::restart(&env);
        })
        .map_err(|e| UpdateError::new(UpdateErrorCode::Failed, e))
    })
    .await
}

/// Called when the window has loaded. Returns the version if it was installed just now.
#[tauri::command]
pub fn finish_update() -> Option<String> {
    update::finish_update()
}

#[tauri::command]
pub fn open_release_page(version: Option<String>) -> Result<(), String> {
    let url = update::release_page_url(version.as_deref());
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reset_usage_stats() -> Result<UsageStats, String> {
    reset_usage_stats_on_disk()
}

#[tauri::command]
pub async fn optimize_images(
    app: tauri::AppHandle,
    watch_state: tauri::State<'_, WatchManager>,
    api_state: tauri::State<'_, ApiManager>,
    cancel_state: tauri::State<'_, CancelManager>,
    paths: Vec<String>,
    queue_items: Option<Vec<ScannedImageItem>>,
    options: AppConfig,
) -> Result<BatchSummary, String> {
    if cancel_state
        .running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("Another optimization batch is already running.".to_string());
    }
    let _run_guard = BatchRunGuard(Arc::clone(&cancel_state.running));
    cancel_state.cancelled.store(false, Ordering::SeqCst);
    let cancel_flag = Arc::clone(&cancel_state.cancelled);

    let saved_opts = save_config_preserving_stats(&options).unwrap_or_else(|_| options.sanitized());
    watch_state.update_live_config(saved_opts.clone());
    api_state.update_live_config(saved_opts.clone());

    tauri::async_runtime::spawn_blocking(move || {
        let _keep_guard_alive = _run_guard;
        let started = Instant::now();
        let files = match queue_items {
            Some(items) if !items.is_empty() => items,
            _ => {
                let exclude_dir = if saved_opts.output_mode == OutputMode::Dedicated {
                    Some(effective_dedicated_output_dir(&saved_opts))
                } else {
                    None
                };
                collect_scanned_images(&paths, exclude_dir.as_deref())
            }
        };
        let total = files.len();

        let _ = app.emit("optimization-started", OptimizationStartedEvent { total });

        if total == 0 {
            let empty_summary = BatchSummary {
                total_files: 0,
                succeeded: 0,
                kept_original: 0,
                failed: 0,
                cancelled: false,
                total_original_size: 0,
                total_new_size: 0,
                total_saved_bytes: 0,
                total_saved_percent: 0.0,
                elapsed_ms: 0,
            };
            let _ = app.emit("optimization-finished", empty_summary.clone());
            return Ok(empty_summary);
        }

        let completed_counter = Arc::new(AtomicUsize::new(0));
        let allocator = OutputPathAllocator::new();

        let results: Vec<Option<FileProcessResult>> = files
            .par_iter()
            .map(|item| {
                if cancel_flag.load(Ordering::Relaxed) {
                    return None;
                }
                let res = process_single_image_with_allocator(
                    &PathBuf::from(&item.input_path),
                    item.rel_dir.as_deref().map(Path::new),
                    item.source_root.as_deref().map(Path::new),
                    &saved_opts,
                    Some(&allocator),
                );
                let completed = completed_counter.fetch_add(1, Ordering::SeqCst) + 1;

                let _ = app.emit(
                    "optimization-progress",
                    OptimizationProgressEvent {
                        completed,
                        total,
                        result: res.clone(),
                    },
                );

                Some(res)
            })
            .collect();

        let was_cancelled = cancel_flag.load(Ordering::Relaxed);
        let mut succeeded = 0usize;
        let mut kept_original = 0usize;
        let mut failed = 0usize;
        let mut total_original_size = 0u64;
        let mut total_new_size = 0u64;

        for r in results.into_iter().flatten() {
            match r.status.as_str() {
                "ok" => {
                    succeeded += 1;
                    total_original_size += r.original_size;
                    total_new_size += r.new_size;
                }
                "kept_original" => {
                    kept_original += 1;
                    total_original_size += r.original_size;
                    total_new_size += r.new_size;
                }
                _ => {
                    failed += 1;
                }
            }
        }

        let total_saved_bytes = total_original_size as i64 - total_new_size as i64;
        let total_saved_percent = if total_original_size > 0 {
            (total_saved_bytes as f64 / total_original_size as f64) * 100.0
        } else {
            0.0
        };

        let ok_count = (succeeded + kept_original) as u64;
        if ok_count > 0 {
            let updated_stats = record_usage_stats(
                ok_count,
                total_original_size,
                total_saved_bytes.max(0) as u64,
            );
            let _ = app.emit("stats-updated", updated_stats);
        }

        let summary = BatchSummary {
            total_files: total,
            succeeded,
            kept_original,
            failed,
            cancelled: was_cancelled,
            total_original_size,
            total_new_size,
            total_saved_bytes,
            total_saved_percent,
            elapsed_ms: started.elapsed().as_millis(),
        };

        let _ = app.emit("optimization-finished", summary.clone());
        Ok(summary)
    })
    .await
    .map_err(|e| format!("Optimization task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_state_take_open_resets_atomically() {
        let state = OverlayState::new();
        assert!(!state.take_open());

        state.set_open(true);
        assert!(state.take_open());
        assert!(!state.take_open());

        state.set_open(true);
        state.set_open(false);
        assert!(!state.take_open());
    }
}
