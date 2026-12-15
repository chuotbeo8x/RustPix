use crate::api::{ApiManager, ApiStatus};
use crate::clipboard;
use crate::config::{
    default_dedicated_output_dir, effective_dedicated_output_dir, load_or_init_config,
    portable_app_dir, record_usage_stats, reset_usage_stats_on_disk, save_config_to_disk,
    AppConfig, HttpApiConfig, OutputMode, UsageStats, WatchFolderConfig,
};
use crate::favicon::{self, FaviconBundleResult};
use crate::processor::{
    build_comparison_preview, build_live_comparison_preview, bytes_to_data_url,
    collect_scanned_images, file_to_data_url, inspect_image_metadata as inspect_meta_impl,
    optimize_bytes_in_memory, process_single_image_with_context, ComparisonPreview,
    FileProcessResult, ImageMetadataInfo, LiveComparisonPreview, ScannedImageItem,
};
use crate::shell_ext;
use crate::watcher::{WatchManager, WatchStatus};
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::Emitter;
use tauri_plugin_dialog::DialogExt;

/// Startup paths supplied via Windows Explorer context menu (`--gui-optimize`).
pub struct StartupPaths(pub Mutex<Vec<String>>);

/// Shared cancellation flag for active batch optimization runs.
pub struct CancelManager(pub Arc<AtomicBool>);

impl CancelManager {
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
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
    let clean = config.sanitized();
    watch_state.update_live_config(clean.clone());
    api_state.update_live_config(clean.clone());
    let path = save_config_to_disk(&clean)?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn pick_files(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Chọn ảnh để tối ưu")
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
pub async fn pick_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Chọn thư mục chứa ảnh")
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
pub async fn pick_watermark_image(app: tauri::AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Chọn ảnh logo Watermark")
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
    state: tauri::State<'_, WatchManager>,
    watch: WatchFolderConfig,
    mut options: AppConfig,
) -> Result<WatchStatus, String> {
    options.watch_folder = watch.sanitized();
    let clean = options.sanitized();
    let _ = save_config_to_disk(&clean);
    state.start_or_update(app, clean.watch_folder.clone(), clean)
}

#[tauri::command]
pub fn get_api_status(state: tauri::State<'_, ApiManager>) -> ApiStatus {
    state.status()
}

#[tauri::command]
pub fn configure_http_api(
    app: tauri::AppHandle,
    state: tauri::State<'_, ApiManager>,
    api: HttpApiConfig,
    mut options: AppConfig,
) -> Result<ApiStatus, String> {
    options.http_api = api.sanitized();
    let clean = options.sanitized();
    let _ = save_config_to_disk(&clean);
    state.start_or_update(Some(app), clean.http_api.clone(), clean)
}

#[tauri::command]
pub fn cancel_optimization(state: tauri::State<'_, CancelManager>) {
    state.0.store(true, Ordering::SeqCst);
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
    watch_state: tauri::State<'_, WatchManager>,
    api_state: tauri::State<'_, ApiManager>,
) -> Result<ConfigResponse, String> {
    let default_cfg = AppConfig::default();
    watch_state.update_live_config(default_cfg.clone());
    api_state.update_live_config(default_cfg.clone());
    let path = save_config_to_disk(&default_cfg)?;
    Ok(ConfigResponse {
        config: default_cfg,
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
    input_path: String,
    options: AppConfig,
) -> Result<LiveComparisonPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        build_live_comparison_preview(&PathBuf::from(input_path), &options)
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
        let raw = std::fs::read(&p)
            .map_err(|e| format!("Không thể đọc ảnh {}: {e}", p.display()))?;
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
) -> Result<FaviconBundleResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let out_pb = output_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        favicon::generate_favicon_bundle(&PathBuf::from(input_path), out_pb.as_deref())
    })
    .await
    .map_err(|e| format!("Favicon generation task failed: {e}"))?
}

#[tauri::command]
pub fn get_context_menu_status() -> bool {
    shell_ext::is_context_menu_installed()
}

#[tauri::command]
pub fn set_context_menu_enabled(enabled: bool) -> Result<bool, String> {
    if enabled {
        shell_ext::install_context_menu()?;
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
    let clean_options = options.sanitized();
    watch_state.update_live_config(clean_options.clone());
    api_state.update_live_config(clean_options.clone());
    cancel_state.0.store(false, Ordering::SeqCst);
    let cancel_flag = Arc::clone(&cancel_state.0);
    let _ = save_config_to_disk(&clean_options);

    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let files = match queue_items {
            Some(items) if !items.is_empty() => items,
            _ => {
                let exclude_dir = if clean_options.output_mode == OutputMode::Dedicated {
                    Some(effective_dedicated_output_dir(&clean_options))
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

        let results: Vec<Option<FileProcessResult>> = files
            .par_iter()
            .map(|item| {
                if cancel_flag.load(Ordering::Relaxed) {
                    return None;
                }
                let res = process_single_image_with_context(
                    &PathBuf::from(&item.input_path),
                    item.rel_dir.as_deref().map(Path::new),
                    item.source_root.as_deref().map(Path::new),
                    &clean_options,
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
