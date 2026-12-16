use crate::clipboard::CLIPBOARD_SUBDIR;
use crate::config::{
    effective_dedicated_output_dir, record_usage_stats, AppConfig, WatchFolderConfig,
};
use crate::processor;
use notify::{recommended_watcher, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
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
    pub preset_id: Option<String>,
    pub output_dir: Option<String>,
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
        let initial_watch = initial_config.watch_folder.sanitized();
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
                    preset_id: initial_watch.preset_id,
                    output_dir: initial_watch.output_dir,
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
                guard.status.preset_id = clean_watch.preset_id.clone();
                guard.status.output_dir = clean_watch.output_dir.clone();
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
                guard.status.preset_id = clean_watch.preset_id.clone();
                guard.status.output_dir = clean_watch.output_dir.clone();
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
                guard.status.preset_id = clean_watch.preset_id.clone();
                guard.status.output_dir = clean_watch.output_dir.clone();
                guard.status.error = Some(msg.clone());
                guard.status.clone()
            };
            let _ = app.emit("watch-status", status.clone());
            return Err(msg);
        }

        let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
        let mut watcher =
            recommended_watcher(tx).map_err(|e| format!("Không thể khởi tạo Watch Folder: {e}"))?;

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
        let watch_root = folder_path.clone();

        let worker = std::thread::spawn(move || {
            run_watch_supervisor(
                rx,
                thread_stop,
                thread_cfg,
                thread_inner,
                thread_app,
                watch_root,
            );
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
            guard.status.preset_id = clean_watch.preset_id;
            guard.status.output_dir = clean_watch.output_dir;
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
        processor::is_excluded_output_dir_name(&name) || name.eq_ignore_ascii_case(CLIPBOARD_SUBDIR)
    }) {
        return true;
    }
    if let Some(ex) = exclude_dir {
        if processor::is_same_or_inside(path, ex) {
            return true;
        }
    }
    false
}

fn wait_until_file_stable(path: &Path, stop_flag: &AtomicBool) -> bool {
    let mut prev_len: Option<u64> = None;
    for _ in 0..12 {
        if stop_flag.load(Ordering::Relaxed) {
            return false;
        }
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
        std::thread::sleep(Duration::from_millis(200));
    }
    prev_len.is_some_and(|l| l > 0)
}

fn canonical_watch_key(path: &Path) -> PathBuf {
    let norm = processor::normalize_compare_path(path);
    #[cfg(windows)]
    {
        PathBuf::from(norm.to_string_lossy().to_ascii_lowercase())
    }
    #[cfg(not(windows))]
    {
        norm
    }
}

fn derive_watch_context(file_path: &Path, watch_root: &Path) -> Option<PathBuf> {
    let norm_file = processor::normalize_compare_path(file_path);
    let norm_root = processor::normalize_compare_path(watch_root);
    let root_name = norm_root
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let sub_rel = norm_file
        .parent()
        .and_then(|par| par.strip_prefix(&norm_root).ok())
        .filter(|r| !r.as_os_str().is_empty())
        .map(Path::to_path_buf);
    let combined = match (root_name, sub_rel) {
        (Some(rn), Some(sr)) => Some(rn.join(sr)),
        (Some(rn), None) => Some(rn),
        (None, Some(sr)) => Some(sr),
        (None, None) => None,
    };
    combined.map(|p| processor::sanitize_rel_dir(&p))
}

struct WatchStateShared {
    cooldown: Duration,
    recently_processed: Mutex<HashMap<PathBuf, Instant>>,
    in_flight: Mutex<HashSet<PathBuf>>,
}

impl WatchStateShared {
    fn new(cooldown: Duration) -> Self {
        Self {
            cooldown,
            recently_processed: Mutex::new(HashMap::new()),
            in_flight: Mutex::new(HashSet::new()),
        }
    }

    fn try_claim(&self, key: &PathBuf) -> bool {
        let now = Instant::now();
        {
            let mut rec = self
                .recently_processed
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            rec.retain(|_, ts| now.duration_since(*ts) < self.cooldown);
            if rec.contains_key(key) {
                return false;
            }
        }
        let mut flight = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        flight.insert(key.clone())
    }

    fn mark_finished(&self, in_key: &PathBuf, out_path: Option<&str>) {
        let now = Instant::now();
        {
            let mut rec = self
                .recently_processed
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            rec.insert(in_key.clone(), now);
            if let Some(out_str) = out_path.filter(|s| !s.is_empty()) {
                let out_key = canonical_watch_key(Path::new(out_str));
                rec.insert(out_key, now);
            }
        }
        let mut flight = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        flight.remove(in_key);
    }

    fn release_only(&self, in_key: &PathBuf) {
        let mut flight = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        flight.remove(in_key);
    }
}

fn run_watch_supervisor(
    rx: mpsc::Receiver<notify::Result<Event>>,
    stop_flag: Arc<AtomicBool>,
    live_config: Arc<RwLock<AppConfig>>,
    inner: Arc<Mutex<WatchInner>>,
    app: AppHandle,
    watch_root: PathBuf,
) {
    let shared_state = Arc::new(WatchStateShared::new(Duration::from_secs(4)));
    let (work_tx, work_rx) = mpsc::sync_channel::<PathBuf>(256);
    let shared_rx = Arc::new(Mutex::new(work_rx));

    let mut worker_handles = Vec::with_capacity(2);
    for _ in 0..2 {
        let wrx = Arc::clone(&shared_rx);
        let wstop = Arc::clone(&stop_flag);
        let wcfg = Arc::clone(&live_config);
        let winner = Arc::clone(&inner);
        let wapp = app.clone();
        let wroot = watch_root.clone();
        let wstate = Arc::clone(&shared_state);

        worker_handles.push(std::thread::spawn(move || loop {
            if wstop.load(Ordering::Relaxed) {
                break;
            }
            let next_path = {
                let guard = wrx.lock().unwrap_or_else(|e| e.into_inner());
                guard.recv_timeout(Duration::from_millis(200))
            };
            let path = match next_path {
                Ok(p) => p,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };

            let key = canonical_watch_key(&path);
            if !wait_until_file_stable(&path, &wstop) {
                wstate.release_only(&key);
                continue;
            }

            let cfg = wcfg
                .read()
                .map(|g| g.clone())
                .unwrap_or_default()
                .resolve_for_watch();
            let ex_dir = if cfg.output_mode == crate::config::OutputMode::Dedicated {
                Some(effective_dedicated_output_dir(&cfg))
            } else {
                None
            };
            if should_skip_path(&path, ex_dir.as_deref())
                || !processor::is_supported_image(&path)
                || !path.is_file()
            {
                wstate.release_only(&key);
                continue;
            }

            let rel_dir = derive_watch_context(&path, &wroot);
            let result = processor::process_single_image_with_context(
                &path,
                rel_dir.as_deref(),
                Some(&wroot),
                &cfg,
            );

            wstate.mark_finished(&key, Some(&result.output_path));

            if result.status != "error" {
                let saved = if result.saved_bytes > 0 {
                    result.saved_bytes as u64
                } else {
                    0
                };
                let stats = record_usage_stats(1, result.original_size, saved);
                let _ = wapp.emit("stats-updated", stats);
            }

            if let Ok(mut guard) = winner.lock() {
                if result.status != "error" {
                    guard.status.processed_count += 1;
                }
                guard.status.last_file = Some(result.file_name.clone());
                let status_snapshot = guard.status.clone();
                drop(guard);
                let _ = wapp.emit("watch-status", status_snapshot);
            }

            let _ = wapp.emit("watch-file-processed", result);
        }));
    }

    while !stop_flag.load(Ordering::Relaxed) {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Ok(event)) => {
                let is_relevant = matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_));
                if !is_relevant {
                    continue;
                }
                let cfg = live_config
                    .read()
                    .map(|g| g.clone())
                    .unwrap_or_default()
                    .resolve_for_watch();
                let ex_dir = if cfg.output_mode == crate::config::OutputMode::Dedicated {
                    Some(effective_dedicated_output_dir(&cfg))
                } else {
                    None
                };

                for path in event.paths {
                    if stop_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    if should_skip_path(&path, ex_dir.as_deref())
                        || !processor::is_supported_image(&path)
                        || !path.is_file()
                    {
                        continue;
                    }
                    let key = canonical_watch_key(&path);
                    if shared_state.try_claim(&key) && work_tx.try_send(path).is_err() {
                        shared_state.release_only(&key);
                    }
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

    drop(work_tx);
    for handle in worker_handles {
        let _ = handle.join();
    }
}
