use crate::clipboard::CLIPBOARD_SUBDIR;
use crate::config::{
    effective_dedicated_output_dir, AppConfig, WatchFolderConfig, DEFAULT_DEDICATED_OUTPUT_DIR_NAME,
};
use crate::processor::{self, OUTPUT_SUBDIR};
use notify::{recommended_watcher, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Default)]
pub struct WatchStatus {
    pub active: bool,
    pub folder_path: Option<String>,
    pub recursive: bool,
    pub processed_count: usize,
    pub last_file: Option<String>,
    pub error: Option<String>,
}

struct WatchInner {
    watcher: Option<RecommendedWatcher>,
    stop_flag: Option<Arc<AtomicBool>>,
    worker: Option<JoinHandle<()>>,
    status: WatchStatus,
}

/// Thread-safe Tauri managed state controlling the background Watch Folder daemon.
pub struct WatchManager {
    live_config: Arc<RwLock<AppConfig>>,
    inner: Arc<Mutex<WatchInner>>,
}

impl WatchManager {
    pub fn new(initial_config: AppConfig) -> Self {
        let initial_watch = initial_config.watch_folder.clone();
        Self {
            live_config: Arc::new(RwLock::new(initial_config)),
            inner: Arc::new(Mutex::new(WatchInner {
                watcher: None,
                stop_flag: None,
                worker: None,
                status: WatchStatus {
                    active: false,
                    folder_path: initial_watch.folder_path,
                    recursive: initial_watch.recursive,
                    processed_count: 0,
                    last_file: None,
                    error: None,
                },
            })),
        }
    }

    pub fn update_live_config(&self, cfg: AppConfig) {
        if let Ok(mut guard) = self.live_config.write() {
            *guard = cfg;
        }
    }

    pub fn current_config(&self) -> AppConfig {
        self.live_config
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn minimize_to_tray(&self) -> bool {
        self.live_config
            .read()
            .map(|g| g.minimize_to_tray)
            .unwrap_or(true)
    }

    pub fn status(&self) -> WatchStatus {
        self.inner
            .lock()
            .map(|g| g.status.clone())
            .unwrap_or_default()
    }

    pub fn stop(&self, app: Option<&AppHandle>) -> WatchStatus {
        let (flag_opt, handle_opt, next_status) = {
            let mut guard = match self.inner.lock() {
                Ok(g) => g,
                Err(_) => return WatchStatus::default(),
            };
            guard.watcher = None;
            let flag = guard.stop_flag.take();
            let handle = guard.worker.take();
            guard.status.active = false;
            guard.status.error = None;
            (flag, handle, guard.status.clone())
        };

        if let Some(flag) = flag_opt {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(handle) = handle_opt {
            let _ = handle.join();
        }
        if let Some(app_handle) = app {
            let _ = app_handle.emit("watch-status", next_status.clone());
        }
        next_status
    }

    pub fn start_or_update(
        &self,
        app: AppHandle,
        watch_cfg: WatchFolderConfig,
        full_config: AppConfig,
    ) -> Result<WatchStatus, String> {
        let clean_watch = watch_cfg.sanitized();
        self.update_live_config(full_config);
        self.stop(None);

        if !clean_watch.enabled {
            let status = {
                let mut guard = self
                    .inner
                    .lock()
                    .map_err(|_| "Watch state mutex poisoned".to_string())?;
                guard.status.active = false;
                guard.status.folder_path = clean_watch.folder_path.clone();
                guard.status.recursive = clean_watch.recursive;
                guard.status.error = None;
                guard.status.clone()
            };
            let _ = app.emit("watch-status", status.clone());
            return Ok(status);
        }

        let Some(folder_str) = clean_watch.folder_path.clone() else {
            let msg = "Vui lòng chọn thư mục cần giám sát.".to_string();
            let status = {
                let mut guard = self
                    .inner
                    .lock()
                    .map_err(|_| "Watch state mutex poisoned".to_string())?;
                guard.status.active = false;
                guard.status.folder_path = None;
                guard.status.recursive = clean_watch.recursive;
                guard.status.error = Some(msg.clone());
                guard.status.clone()
            };
            let _ = app.emit("watch-status", status.clone());
            return Err(msg);
        };

        let folder_path = PathBuf::from(&folder_str);
        if !folder_path.exists() || !folder_path.is_dir() {
            let msg = format!("Thư mục giám sát không tồn tại: {folder_str}");
            let status = {
                let mut guard = self
                    .inner
                    .lock()
                    .map_err(|_| "Watch state mutex poisoned".to_string())?;
                guard.status.active = false;
                guard.status.folder_path = Some(folder_str);
                guard.status.recursive = clean_watch.recursive;
                guard.status.error = Some(msg.clone());
                guard.status.clone()
            };
            let _ = app.emit("watch-status", status.clone());
            return Err(msg);
        }

        let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
        let mut watcher = recommended_watcher(tx)
            .map_err(|e| format!("Không thể khởi tạo Watch Folder: {e}"))?;

        let mode = if clean_watch.recursive {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        watcher
            .watch(&folder_path, mode)
            .map_err(|e| format!("Không thể theo dõi thư mục {folder_str}: {e}"))?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop_flag);
        let thread_cfg = Arc::clone(&self.live_config);
        let thread_inner = Arc::clone(&self.inner);
        let thread_app = app.clone();

        let worker = std::thread::spawn(move || {
            run_watch_loop(rx, thread_stop, thread_cfg, thread_inner, thread_app);
        });

        let status = {
            let mut guard = self
                .inner
                .lock()
                .map_err(|_| "Watch state mutex poisoned".to_string())?;
            guard.watcher = Some(watcher);
            guard.stop_flag = Some(stop_flag);
            guard.worker = Some(worker);
            guard.status.active = true;
            guard.status.folder_path = Some(folder_str);
            guard.status.recursive = clean_watch.recursive;
            guard.status.error = None;
            guard.status.clone()
        };

        let _ = app.emit("watch-status", status.clone());
        Ok(status)
    }
}

fn should_skip_path(path: &Path, exclude_dir: Option<&Path>) -> bool {
    if path.components().any(|comp| {
        let name = comp.as_os_str().to_string_lossy();
        name == OUTPUT_SUBDIR
            || name == CLIPBOARD_SUBDIR
            || name == DEFAULT_DEDICATED_OUTPUT_DIR_NAME
            || name == "rustpix_favicons"
    }) {
        return true;
    }
    if let Some(ex) = exclude_dir {
        if path.starts_with(ex) {
            return true;
        }
    }
    false
}

fn wait_until_file_stable(path: &Path) -> bool {
    let mut prev_len: Option<u64> = None;
    for _ in 0..12 {
        if let Ok(meta) = fs::metadata(path) {
            let len = meta.len();
            if len > 0 {
                if prev_len == Some(len) {
                    return true;
                }
                prev_len = Some(len);
            }
        } else {
            return false;
        }
        std::thread::sleep(Duration::from_millis(220));
    }
    prev_len.is_some_and(|l| l > 0)
}

fn run_watch_loop(
    rx: mpsc::Receiver<notify::Result<Event>>,
    stop_flag: Arc<AtomicBool>,
    live_config: Arc<RwLock<AppConfig>>,
    inner: Arc<Mutex<WatchInner>>,
    app: AppHandle,
) {
    let mut recently_processed: HashMap<PathBuf, Instant> = HashMap::new();
    let cooldown = Duration::from_secs(5);

    while !stop_flag.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Ok(event)) => {
                let is_relevant = matches!(
                    event.kind,
                    EventKind::Create(_) | EventKind::Modify(_)
                );
                if !is_relevant {
                    continue;
                }

                // Prune expired cooldown entries periodically
                let now = Instant::now();
                recently_processed.retain(|_, ts| now.duration_since(*ts) < cooldown);

                for path in event.paths {
                    if stop_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    let cfg = live_config
                        .read()
                        .map(|g| g.clone())
                        .unwrap_or_default();
                    let ex_dir = effective_dedicated_output_dir(&cfg);
                    if should_skip_path(&path, Some(ex_dir.as_path()))
                        || !processor::is_supported_image(&path)
                        || !path.is_file()
                    {
                        continue;
                    }

                    let key = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                    if recently_processed.contains_key(&key) {
                        continue;
                    }

                    if !wait_until_file_stable(&path) {
                        continue;
                    }

                    recently_processed.insert(key, Instant::now());
                    recently_processed.insert(path.clone(), Instant::now());

                    let result = processor::process_single_image(&path, &cfg);

                    if !result.output_path.is_empty() {
                        let out_p = PathBuf::from(&result.output_path);
                        let out_key = fs::canonicalize(&out_p).unwrap_or(out_p);
                        recently_processed.insert(out_key, Instant::now());
                    }

                    if let Ok(mut guard) = inner.lock() {
                        if result.status != "error" {
                            guard.status.processed_count += 1;
                        }
                        guard.status.last_file = Some(result.file_name.clone());
                        let status_snapshot = guard.status.clone();
                        drop(guard);
                        let _ = app.emit("watch-status", status_snapshot);
                    }

                    let _ = app.emit("watch-file-processed", result);
                }
            }
            Ok(Err(err)) => {
                if let Ok(mut guard) = inner.lock() {
                    guard.status.error = Some(format!("Watch error: {err}"));
                    let status_snapshot = guard.status.clone();
                    drop(guard);
                    let _ = app.emit("watch-status", status_snapshot);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}
