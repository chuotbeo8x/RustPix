use crate::api::{ApiManager, ApiStatus};
use crate::clipboard;
use crate::config::{
    default_dedicated_output_dir, effective_dedicated_output_dir, generate_api_token,
    load_or_init_config, portable_app_dir, record_usage_stats, reset_usage_stats_on_disk,
    save_config_preserving_stats, AppConfig, HttpApiConfig, OutputMode, UsageStats,
    WatchFolderConfig,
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
