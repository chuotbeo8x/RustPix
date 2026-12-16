use crate::config::{
    self, constant_time_eq, is_loopback_host, record_usage_stats, AppConfig, HttpApiConfig,
    OutputFormat,
};
use crate::processor::{
    self, collect_scanned_images, process_single_image_with_allocator, FileProcessResult,
    OutputPathAllocator,
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tiny_http::{Header, Request, Response, Server, StatusCode};

const MAX_BODY_BYTES: u64 = 100 * 1024 * 1024;
const MAX_CONCURRENT_HEAVY_JOBS: usize = 4;

#[derive(Debug, Clone, Serialize, Default)]
pub struct ApiStatus {
    pub active: bool,
    pub host: String,
    pub port: u16,
    pub url: String,
    pub auth_required: bool,
    pub allow_paths_endpoint: bool,
    pub default_preset_id: Option<String>,
    pub request_count: usize,
    pub error: Option<String>,
}

struct ApiInner {
    stop_flag: Option<Arc<AtomicBool>>,
    worker: Option<JoinHandle<()>>,
    status: ApiStatus,
}

struct HeavyJobLimiter {
    active: Mutex<usize>,
    cv: Condvar,
    max: usize,
}

impl HeavyJobLimiter {
    fn new(max: usize) -> Self {
        Self {
            active: Mutex::new(0),
            cv: Condvar::new(),
            max: max.max(1),
        }
    }

    fn acquire(self: &Arc<Self>) -> HeavyJobPermit {
        let mut count = self.active.lock().unwrap_or_else(|e| e.into_inner());
        while *count >= self.max {
            count = self.cv.wait(count).unwrap_or_else(|e| e.into_inner());
        }
        *count += 1;
        HeavyJobPermit {
            limiter: Arc::clone(self),
        }
    }

    fn wait_idle(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let mut count = self.active.lock().unwrap_or_else(|e| e.into_inner());
        while *count > 0 {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let (guard, res) = self
                .cv
                .wait_timeout(count, deadline.saturating_duration_since(now))
                .unwrap_or_else(|e| e.into_inner());
            count = guard;
            if res.timed_out() {
                break;
            }
        }
    }
}

struct HeavyJobPermit {
    limiter: Arc<HeavyJobLimiter>,
}

impl Drop for HeavyJobPermit {
    fn drop(&mut self) {
        let mut count = self
            .limiter
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *count = count.saturating_sub(1);
        self.limiter.cv.notify_all();
    }
}

/// Thread-safe Tauri managed state controlling the embedded Local HTTP API server.
pub struct ApiManager {
    live_config: Arc<RwLock<AppConfig>>,
    inner: Arc<Mutex<ApiInner>>,
}

impl ApiManager {
    pub fn new(initial_config: AppConfig) -> Self {
        let cfg = initial_config.http_api.sanitized();
        let url = format!("http://{}:{}", cfg.host, cfg.port);
        Self {
            live_config: Arc::new(RwLock::new(initial_config)),
            inner: Arc::new(Mutex::new(ApiInner {
                stop_flag: None,
                worker: None,
                status: ApiStatus {
                    active: false,
                    host: cfg.host,
                    port: cfg.port,
                    url,
                    auth_required: true,
                    allow_paths_endpoint: cfg.allow_paths_endpoint,
                    default_preset_id: cfg.default_preset_id,
                    request_count: 0,
                    error: None,
                },
            })),
        }
    }

    pub fn update_live_config(&self, cfg: AppConfig) {
        let clean_api = cfg.http_api.sanitized();
        if let Ok(mut guard) = self.live_config.write() {
            *guard = cfg;
        }
        if let Ok(mut inner) = self.inner.lock() {
            inner.status.allow_paths_endpoint = clean_api.allow_paths_endpoint;
            inner.status.default_preset_id = clean_api.default_preset_id;
            inner.status.auth_required = true;
        }
    }

    pub fn status(&self) -> ApiStatus {
        self.inner
            .lock()
            .map(|g| g.status.clone())
            .unwrap_or_default()
    }

    pub fn stop(&self, app: Option<&AppHandle>) -> ApiStatus {
        let (flag_opt, handle_opt, next_status) = {
            let mut guard = match self.inner.lock() {
                Ok(g) => g,
                Err(_) => return ApiStatus::default(),
            };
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
            let _ = app_handle.emit("api-status", next_status.clone());
        }
        next_status
    }

    pub fn start_or_update(
        &self,
        app: Option<AppHandle>,
        api_cfg: HttpApiConfig,
        full_config: AppConfig,
    ) -> Result<ApiStatus, String> {
        let clean_api = api_cfg.sanitized();
        self.update_live_config(full_config);
        self.stop(None);

        let url = format!("http://{}:{}", clean_api.host, clean_api.port);

        if !clean_api.enabled {
            let status = {
                let mut guard = self
                    .inner
                    .lock()
                    .map_err(|_| "API state mutex poisoned".to_string())?;
                guard.status.active = false;
                guard.status.host = clean_api.host;
                guard.status.port = clean_api.port;
                guard.status.url = url;
                guard.status.auth_required = true;
                guard.status.allow_paths_endpoint = clean_api.allow_paths_endpoint;
                guard.status.default_preset_id = clean_api.default_preset_id.clone();
                guard.status.error = None;
                guard.status.clone()
            };
            if let Some(ref a) = app {
                let _ = a.emit("api-status", status.clone());
            }
            return Ok(status);
        }

        let bind_addr = format!("{}:{}", clean_api.host, clean_api.port);
        let server = Server::http(&bind_addr).map_err(|e| {
            let msg = format!("Không thể mở Local HTTP API tại {bind_addr}: {e}");
            if let Ok(mut guard) = self.inner.lock() {
                guard.status.active = false;
                guard.status.host = clean_api.host.clone();
                guard.status.port = clean_api.port;
                guard.status.url = url.clone();
                guard.status.error = Some(msg.clone());
                if let Some(ref a) = app {
                    let _ = a.emit("api-status", guard.status.clone());
                }
            }
            msg
        })?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop_flag);
        let thread_cfg = Arc::clone(&self.live_config);
        let thread_inner = Arc::clone(&self.inner);
        let thread_app = app.clone();
        let limiter = Arc::new(HeavyJobLimiter::new(MAX_CONCURRENT_HEAVY_JOBS));
        let req_count = Arc::new(AtomicUsize::new(0));

        let worker = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match server.recv_timeout(Duration::from_millis(200)) {
                    Ok(Some(req)) => {
                        let cfg_snapshot = thread_cfg.read().map(|g| g.clone()).unwrap_or_default();
                        dispatch_request(
                            req,
                            cfg_snapshot,
                            false,
                            Arc::clone(&limiter),
                            thread_app.clone(),
                        );

                        let cnt = req_count.fetch_add(1, Ordering::Relaxed) + 1;
                        if let Ok(mut guard) = thread_inner.lock() {
                            guard.status.request_count = cnt;
                            let snapshot = guard.status.clone();
                            drop(guard);
                            if let Some(ref a) = thread_app {
                                let _ = a.emit("api-status", snapshot);
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
            limiter.wait_idle(Duration::from_secs(5));
        });

        let status = {
            let mut guard = self
                .inner
                .lock()
                .map_err(|_| "API state mutex poisoned".to_string())?;
            guard.stop_flag = Some(stop_flag);
            guard.worker = Some(worker);
            guard.status.active = true;
            guard.status.host = clean_api.host;
            guard.status.port = clean_api.port;
            guard.status.url = url;
            guard.status.auth_required = true;
            guard.status.allow_paths_endpoint = clean_api.allow_paths_endpoint;
            guard.status.default_preset_id = clean_api.default_preset_id;
            guard.status.error = None;
            guard.status.clone()
        };

        if let Some(ref a) = app {
            let _ = a.emit("api-status", status.clone());
        }
        Ok(status)
    }
}

/// Runs a blocking Local HTTP API server for CLI (`rustpix serve`).
pub fn run_blocking_server(
    host: &str,
    port: u16,
    allow_lan: bool,
    config: AppConfig,
) -> Result<(), String> {
    if !allow_lan && !is_loopback_host(host) {
        return Err(format!(
            "Refusing to bind non-loopback host '{host}' without explicit --allow-lan flag."
        ));
    }
    let bind_addr = format!("{host}:{port}");
    let server = Server::http(&bind_addr)
        .map_err(|e| format!("Failed to bind HTTP server at {bind_addr}: {e}"))?;
    let limiter = Arc::new(HeavyJobLimiter::new(MAX_CONCURRENT_HEAVY_JOBS));

    println!("RustPix Local HTTP API listening at http://{bind_addr}");
    println!("Auth: Authorization: Bearer <http_api.api_token from config.json>");
    println!("Endpoints:");
    println!("  GET  /health");
    println!("  GET  /presets");
    println!("  POST /optimize[?format=webp|jpeg|png|auto|original&quality=80&max_width=1600&dssim=0.006&preset=web-blog]");
    if config.http_api.allow_paths_endpoint {
        println!("  POST /optimize-paths   (enabled; JSON: {{\"paths\": [\"...\"], \"preset\": \"...\"}})");
    } else {
        println!("  POST /optimize-paths   (disabled by default; enable http_api.allow_paths_endpoint to allow)");
    }

    loop {
        match server.recv_timeout(Duration::from_millis(500)) {
            Ok(Some(req)) => {
                dispatch_request(req, config.clone(), allow_lan, Arc::clone(&limiter), None);
            }
            Ok(None) => {}
            Err(e) => return Err(format!("HTTP server receive error: {e}")),
        }
    }
}

#[derive(Deserialize)]
struct OptimizePathsPayload {
    paths: Vec<String>,
    preset: Option<String>,
}

fn is_allowed_loopback_origin(origin: &str) -> bool {
    let lower = origin.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost"
    ) {
        return true;
    }
    let Some(rest) = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"))
    else {
        return false;
    };
    if rest.contains('/') || rest.contains('?') || rest.contains('#') || rest.contains('@') {
        return false;
    }
    if let Some(after_v6) = rest.strip_prefix("[::1]") {
        return after_v6.is_empty()
            || after_v6
                .strip_prefix(':')
                .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    }
    let host = match rest.split_once(':') {
        Some((h, port)) => {
            if port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
                return false;
            }
            h
        }
        None => rest,
    };
    matches!(host, "127.0.0.1" | "localhost")
}

fn validate_origin(req: &Request) -> Result<Option<String>, ()> {
    let origin_val = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Origin"))
        .map(|h| h.value.as_str().trim().to_string());
    let Some(origin) = origin_val.filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if is_allowed_loopback_origin(&origin) {
        Ok(Some(origin))
    } else {
        Err(())
    }
}

fn validate_host_header(req: &Request, allow_lan: bool) -> bool {
    if allow_lan {
        return true;
    }
    let Some(host_val) = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Host"))
        .map(|h| h.value.as_str().trim())
    else {
        return true;
    };
    let host_only = if host_val.starts_with('[') {
        host_val
            .split_once(']')
            .map(|(h, _)| format!("{h}]"))
            .unwrap_or_else(|| host_val.to_string())
    } else {
        host_val
            .split_once(':')
            .map(|(h, _)| h.to_string())
            .unwrap_or_else(|| host_val.to_string())
    };
    is_loopback_host(&host_only)
}

fn verify_bearer_token(req: &Request, expected_token: &str) -> bool {
    if expected_token.trim().is_empty() {
        return false;
    }
    let Some(auth) = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .map(|h| h.value.as_str().trim())
    else {
        return false;
    };
    if auth.len() < 7 || !auth[..7].eq_ignore_ascii_case("bearer ") {
        return false;
    }
    let token = auth[7..].trim();
    constant_time_eq(token, expected_token)
}

fn cors_headers(allowed_origin: Option<&str>) -> Vec<Header> {
    let mut headers = Vec::new();
    if let Some(origin) = allowed_origin {
        if let Ok(h) = Header::from_bytes(&b"Access-Control-Allow-Origin"[..], origin.as_bytes()) {
            headers.push(h);
        }
        headers.push(Header::from_bytes(&b"Vary"[..], &b"Origin"[..]).unwrap());
        headers.push(
            Header::from_bytes(
                &b"Access-Control-Allow-Methods"[..],
                &b"GET, POST, OPTIONS"[..],
            )
            .unwrap(),
        );
        headers.push(
            Header::from_bytes(
                &b"Access-Control-Allow-Headers"[..],
                &b"Authorization, Content-Type"[..],
            )
            .unwrap(),
        );
    }
    headers
}

fn send_json(req: Request, status: u16, body: &str, allowed_origin: Option<&str>) {
    let mut resp = Response::from_data(body.as_bytes().to_vec())
        .with_status_code(StatusCode(status))
        .with_header(
            Header::from_bytes(
                &b"Content-Type"[..],
                &b"application/json; charset=utf-8"[..],
            )
            .unwrap(),
        );
    if status == 401 {
        resp.add_header(Header::from_bytes(&b"WWW-Authenticate"[..], &b"Bearer"[..]).unwrap());
    }
    for h in cors_headers(allowed_origin) {
        resp.add_header(h);
    }
    let _ = req.respond(resp);
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(h), Some(l)) = (
                    (bytes[i + 1] as char).to_digit(16),
                    (bytes[i + 2] as char).to_digit(16),
                ) {
                    out.push(((h << 4) | l) as u8);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query_params(raw_url: &str) -> (&str, Vec<(String, String)>) {
    let Some((path, query)) = raw_url.split_once('?') else {
        return (raw_url, Vec::new());
    };
    let params = query
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(k).to_ascii_lowercase(), percent_decode(v))
        })
        .collect();
    (path, params)
}

fn is_truthy_param(v: &str) -> bool {
    matches!(
        v.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn is_falsy_param(v: &str) -> bool {
    matches!(
        v.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "no" | "off"
    )
}

fn apply_query_overrides(base: &AppConfig, params: &[(String, String)]) -> AppConfig {
    let mut cfg = base.clone();

    if let Some((_, preset_val)) = params.iter().find(|(k, _)| k == "preset") {
        cfg.apply_preset_by_id(preset_val);
    }

    let has_positive_dssim = params.iter().any(|(k, v)| {
        k == "dssim" && !is_falsy_param(v) && v.parse::<f64>().is_ok_and(|d| d > 0.0)
    });
    let has_positive_target_kb = params.iter().any(|(k, v)| {
        k == "target_kb" && !is_falsy_param(v) && v.parse::<u32>().is_ok_and(|kb| kb > 0)
    });

    for (k, v) in params {
        match k.as_str() {
            "format" => match v.to_ascii_lowercase().as_str() {
                "original" => cfg.output_format = OutputFormat::Original,
                "auto" => cfg.output_format = OutputFormat::Auto,
                "jpeg" | "jpg" => cfg.output_format = OutputFormat::Jpeg,
                "png" => cfg.output_format = OutputFormat::Png,
                "webp" => cfg.output_format = OutputFormat::Webp,
                "avif" => cfg.output_format = OutputFormat::Avif,
                _ => {}
            },
            "quality" => {
                if let Ok(q) = v.parse::<u8>() {
                    cfg.quality = q.clamp(1, 100);
                    if !has_positive_dssim && !has_positive_target_kb {
                        cfg.dssim_enabled = false;
                        cfg.target_size_kb = None;
                    }
                }
            }
            "max_width" => {
                if let Ok(w) = v.parse::<u32>() {
                    cfg.max_width = if w > 0 { Some(w) } else { None };
                }
            }
            "max_height" => {
                if let Ok(h) = v.parse::<u32>() {
                    cfg.max_height = if h > 0 { Some(h) } else { None };
                }
            }
            "crop" => {
                let trimmed = v.trim();
                cfg.crop_aspect = if trimmed.is_empty()
                    || is_falsy_param(trimmed)
                    || trimmed.eq_ignore_ascii_case("none")
                {
                    None
                } else {
                    Some(v.clone())
                };
            }
            "auto_trim" => {
                if is_truthy_param(v) {
                    cfg.auto_trim = true;
                } else if is_falsy_param(v) {
                    cfg.auto_trim = false;
                }
            }
            "target_kb" => {
                if is_falsy_param(v) {
                    cfg.target_size_kb = None;
                } else if let Ok(kb) = v.parse::<u32>() {
                    if kb > 0 {
                        cfg.target_size_kb = Some(kb);
                        cfg.dssim_enabled = false;
                    } else {
                        cfg.target_size_kb = None;
                    }
                }
            }
            "bg_color" => {
                cfg.jpeg_bg_color = v.clone();
            }
            "dssim" => {
                if is_falsy_param(v) || v.parse::<f64>().is_ok_and(|d| d <= 0.0) {
                    cfg.dssim_enabled = false;
                } else if let Ok(d) = v.parse::<f64>() {
                    cfg.dssim_enabled = true;
                    cfg.dssim_target = d;
                    if !has_positive_target_kb {
                        cfg.target_size_kb = None;
                    }
                }
            }
            "watermark" => {
                if is_falsy_param(v) {
                    cfg.watermark.enabled = false;
                }
            }
            "no_srgb" => {
                if is_truthy_param(v) {
                    cfg.normalize_srgb = false;
                } else if is_falsy_param(v) {
                    cfg.normalize_srgb = true;
                }
            }
            "preserve_copyright" => {
                if is_truthy_param(v) {
                    cfg.preserve_copyright = true;
                } else if is_falsy_param(v) {
                    cfg.preserve_copyright = false;
                }
            }
            _ => {}
        }
    }

    cfg.sanitized()
}

fn dispatch_request(
    req: Request,
    base_cfg: AppConfig,
    allow_lan: bool,
    limiter: Arc<HeavyJobLimiter>,
    app: Option<AppHandle>,
) {
    if !validate_host_header(&req, allow_lan) {
        send_json(req, 403, r#"{"error":"Forbidden Host header"}"#, None);
        return;
    }

    let allowed_origin = match validate_origin(&req) {
        Ok(origin) => origin,
        Err(()) => {
            send_json(req, 403, r#"{"error":"Origin not allowed"}"#, None);
            return;
        }
    };
    let origin_ref = allowed_origin.as_deref();

    let method = req.method().as_str().to_string();
    let raw_url = req.url().to_string();
    let (path, params) = parse_query_params(&raw_url);

    if method == "OPTIONS" {
        let mut resp = Response::empty(StatusCode(204));
        for h in cors_headers(origin_ref) {
            resp.add_header(h);
        }
        let _ = req.respond(resp);
        return;
    }

    if method == "GET" && path == "/health" {
        let json = serde_json::json!({
            "status": "ok",
            "app": "RustPix",
            "version": env!("CARGO_PKG_VERSION"),
            "auth_required": true,
            "allow_paths_endpoint": base_cfg.http_api.allow_paths_endpoint,
        });
        send_json(req, 200, &json.to_string(), origin_ref);
        return;
    }

    if !verify_bearer_token(&req, &base_cfg.http_api.api_token) {
        send_json(
            req,
            401,
            r#"{"error":"Unauthorized: provide Authorization: Bearer <token>"}"#,
            origin_ref,
        );
        return;
    }

    if method == "GET" && path == "/presets" {
        let body = serde_json::to_string(&base_cfg.presets).unwrap_or_else(|_| "[]".to_string());
        send_json(req, 200, &body, origin_ref);
        return;
    }

    if method == "POST" && path == "/optimize" {
        let owned_params: Vec<(String, String)> = params;
        std::thread::spawn(move || {
            let _permit = limiter.acquire();
            handle_optimize_bytes(
                req,
                &base_cfg,
                &owned_params,
                allowed_origin.as_deref(),
                app,
            );
        });
        return;
    }

    if method == "POST" && path == "/optimize-paths" {
        if !base_cfg.http_api.allow_paths_endpoint {
            send_json(
                req,
                403,
                r#"{"error":"/optimize-paths is disabled in config (http_api.allow_paths_endpoint = false)"}"#,
                origin_ref,
            );
            return;
        }
        std::thread::spawn(move || {
            let _permit = limiter.acquire();
            handle_optimize_paths(req, &base_cfg, allowed_origin.as_deref(), app);
        });
        return;
    }

    send_json(req, 404, r#"{"error":"Not found"}"#, origin_ref);
}

fn handle_optimize_bytes(
    mut req: Request,
    base_cfg: &AppConfig,
    params: &[(String, String)],
    allowed_origin: Option<&str>,
    app: Option<AppHandle>,
) {
    let mut body = Vec::new();
    if let Err(e) = req.as_reader().take(MAX_BODY_BYTES).read_to_end(&mut body) {
        let err = serde_json::json!({ "error": format!("Failed to read body: {e}") });
        send_json(req, 400, &err.to_string(), allowed_origin);
        return;
    }
    if body.is_empty() {
        let err = serde_json::json!({ "error": "Empty request body; send raw image bytes" });
        send_json(req, 400, &err.to_string(), allowed_origin);
        return;
    }

    let api_base = base_cfg.resolve_for_api();
    let effective_cfg = apply_query_overrides(&api_base, params);
    match processor::optimize_bytes_in_memory(&body, None, &effective_cfg) {
        Ok(res) => {
            let saved_bytes = (res.original_size as i64 - res.new_size as i64).max(0) as u64;
            let stats = record_usage_stats(1, res.original_size, saved_bytes);
            if let Some(ref app_handle) = app {
                let _ = app_handle.emit("stats-updated", stats);
            }

            let mut resp = Response::from_data(res.bytes)
                .with_status_code(StatusCode(200))
                .with_header(
                    Header::from_bytes(&b"Content-Type"[..], res.mime_type.as_bytes()).unwrap(),
                )
                .with_header(
                    Header::from_bytes(
                        &b"X-RustPix-Original-Size"[..],
                        res.original_size.to_string().as_bytes(),
                    )
                    .unwrap(),
                )
                .with_header(
                    Header::from_bytes(
                        &b"X-RustPix-New-Size"[..],
                        res.new_size.to_string().as_bytes(),
                    )
                    .unwrap(),
                )
                .with_header(
                    Header::from_bytes(
                        &b"X-RustPix-Saved-Percent"[..],
                        format!("{:.2}", res.saved_percent).as_bytes(),
                    )
                    .unwrap(),
                )
                .with_header(
                    Header::from_bytes(&b"X-RustPix-Content-Type"[..], res.content_type.as_bytes())
                        .unwrap(),
                )
                .with_header(
                    Header::from_bytes(
                        &b"X-RustPix-Quality"[..],
                        res.used_quality.to_string().as_bytes(),
                    )
                    .unwrap(),
                );

            if let Some(dssim) = res.measured_dssim {
                resp.add_header(
                    Header::from_bytes(&b"X-RustPix-DSSIM"[..], format!("{dssim:.6}").as_bytes())
                        .unwrap(),
                );
            }

            for h in cors_headers(allowed_origin) {
                resp.add_header(h);
            }
            let _ = req.respond(resp);
        }
        Err(e) => {
            let err = serde_json::json!({ "error": e });
            send_json(req, 422, &err.to_string(), allowed_origin);
        }
    }
}

fn handle_optimize_paths(
    mut req: Request,
    base_cfg: &AppConfig,
    allowed_origin: Option<&str>,
    app: Option<AppHandle>,
) {
    let mut body = Vec::new();
    if let Err(e) = req.as_reader().take(MAX_BODY_BYTES).read_to_end(&mut body) {
        let err = serde_json::json!({ "error": format!("Failed to read body: {e}") });
        send_json(req, 400, &err.to_string(), allowed_origin);
        return;
    }
    let payload: OptimizePathsPayload = match serde_json::from_slice(&body) {
        Ok(p) => p,
        Err(e) => {
            let err = serde_json::json!({ "error": format!("Invalid JSON payload: {e}") });
            send_json(req, 400, &err.to_string(), allowed_origin);
            return;
        }
    };

    let mut cfg = base_cfg.resolve_for_api();
    if let Some(ref preset_id) = payload.preset {
        cfg.apply_preset_by_id(preset_id);
    }
    let clean_cfg = cfg.sanitized();

    let started = Instant::now();
    let exclude_dir = if clean_cfg.output_mode == crate::config::OutputMode::Dedicated {
        Some(config::effective_dedicated_output_dir(&clean_cfg))
    } else {
        None
    };
    let items = collect_scanned_images(&payload.paths, exclude_dir.as_deref());
    let allocator = OutputPathAllocator::new();
    let results: Vec<FileProcessResult> = items
        .par_iter()
        .map(|item| {
            process_single_image_with_allocator(
                &PathBuf::from(&item.input_path),
                item.rel_dir.as_deref().map(Path::new),
                item.source_root.as_deref().map(Path::new),
                &clean_cfg,
                Some(&allocator),
            )
        })
        .collect();

    let mut ok_count = 0u64;
    let mut failed = 0usize;
    let mut total_orig = 0u64;
    let mut total_new = 0u64;

    for r in &results {
        if r.status == "error" {
            failed += 1;
        } else {
            ok_count += 1;
            total_orig += r.original_size;
            total_new += r.new_size;
        }
    }

    let saved_bytes = total_orig as i64 - total_new as i64;
    let saved_pct = if total_orig > 0 {
        (saved_bytes as f64 / total_orig as f64) * 100.0
    } else {
        0.0
    };

    if ok_count > 0 {
        let stats = record_usage_stats(ok_count, total_orig, saved_bytes.max(0) as u64);
        if let Some(ref app_handle) = app {
            let _ = app_handle.emit("stats-updated", stats);
        }
    }

    let resp_json = serde_json::json!({
        "summary": {
            "total_files": results.len(),
            "succeeded": ok_count,
            "failed": failed,
            "total_original_size": total_orig,
            "total_new_size": total_new,
            "total_saved_bytes": saved_bytes,
            "total_saved_percent": saved_pct,
            "elapsed_ms": started.elapsed().as_millis(),
        },
        "results": results,
    });
    send_json(req, 200, &resp_json.to_string(), allowed_origin);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpStream;

    fn send_http(addr: &str, raw_req: &str) -> String {
        let mut stream = TcpStream::connect(addr).expect("connect test server");
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream.write_all(raw_req.as_bytes()).unwrap();
        let mut resp = String::new();
        let _ = stream.read_to_string(&mut resp);
        resp
    }

    #[test]
    fn http_api_enforces_bearer_origin_host_and_paths_gate() {
        let mut cfg = AppConfig::default();
        cfg.http_api.api_token = "secret-test-token-123".to_string();
        cfg.http_api.allow_paths_endpoint = false;

        let server = Server::http("127.0.0.1:0").unwrap();
        let addr = server.server_addr().to_string();
        let limiter = Arc::new(HeavyJobLimiter::new(2));

        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_t.load(Ordering::Relaxed) {
                if let Ok(Some(req)) = server.recv_timeout(Duration::from_millis(50)) {
                    dispatch_request(req, cfg.clone(), false, Arc::clone(&limiter), None);
                }
            }
        });

        // 1. Unauthorized without token
        let r1 = send_http(
            &addr,
            &format!("GET /presets HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"),
        );
        assert!(r1.starts_with("HTTP/1.1 401"));
        assert!(!r1.contains("Access-Control-Allow-Origin: *"));

        // 2. Public health stays open
        let r2 = send_http(
            &addr,
            &format!("GET /health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"),
        );
        assert!(r2.starts_with("HTTP/1.1 200"));
        assert!(r2.contains("\"auth_required\":true"));

        // 3. Valid Bearer succeeds and rejects foreign origin
        let r3 = send_http(
            &addr,
            &format!(
                "GET /presets HTTP/1.1\r\nHost: {addr}\r\nOrigin: https://evil.example\r\nAuthorization: Bearer secret-test-token-123\r\nConnection: close\r\n\r\n"
            ),
        );
        assert!(r3.starts_with("HTTP/1.1 403"));

        let r4 = send_http(
            &addr,
            &format!(
                "GET /presets HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://localhost:1420\r\nAuthorization: Bearer secret-test-token-123\r\nConnection: close\r\n\r\n"
            ),
        );
        assert!(r4.starts_with("HTTP/1.1 200"));
        assert!(r4.contains("Access-Control-Allow-Origin: http://localhost:1420"));

        // 4. /optimize-paths disabled -> 403
        let body = r#"{"paths":[]}"#;
        let r5 = send_http(
            &addr,
            &format!(
                "POST /optimize-paths HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer secret-test-token-123\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ),
        );
        assert!(r5.starts_with("HTTP/1.1 403"));

        // 5. DNS rebinding host rejection
        let r6 = send_http(
            &addr,
            "GET /health HTTP/1.1\r\nHost: evil.attacker:3845\r\nConnection: close\r\n\r\n",
        );
        assert!(r6.starts_with("HTTP/1.1 403"));

        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
    }

    #[test]
    fn query_percent_decoding_applies_unicode_preset() {
        let base = AppConfig::default();
        let (path, params) = parse_query_params("/optimize?preset=L%C6%B0u+tr%E1%BB%AF&quality=91");
        assert_eq!(path, "/optimize");
        let cfg = apply_query_overrides(&base, &params);
        assert!(cfg.preserve_copyright);
        assert_eq!(cfg.quality, 91);
    }

    #[test]
    fn query_quality_clears_dssim_and_target_kb_and_disable_flags_work() {
        let mut base = AppConfig {
            dssim_enabled: true,
            target_size_kb: Some(250),
            crop_aspect: Some("16:9".to_string()),
            auto_trim: true,
            ..Default::default()
        };
        base.watermark.enabled = true;
        base.http_api.default_preset_id = Some("email".to_string());

        let api_base = base.resolve_for_api();
        assert_eq!(api_base.output_format, OutputFormat::Jpeg);
        assert!(!api_base.watermark.enabled);
        assert_eq!(api_base.crop_aspect, None);
        assert!(!api_base.auto_trim);

        let (_, params) = parse_query_params(
            "/optimize?quality=84&watermark=0&auto_trim=0&crop=none&preserve_copyright=0",
        );
        let cfg = apply_query_overrides(&base, &params);
        assert_eq!(cfg.quality, 84);
        assert!(!cfg.dssim_enabled);
        assert_eq!(cfg.target_size_kb, None);
        assert!(!cfg.watermark.enabled);
        assert_eq!(cfg.crop_aspect, None);
        assert!(!cfg.auto_trim);
        assert!(!cfg.preserve_copyright);

        let (_, dssim_params) = parse_query_params("/optimize?dssim=0.004");
        let dssim_cfg = apply_query_overrides(&base, &dssim_params);
        assert!(dssim_cfg.dssim_enabled);
        assert!((dssim_cfg.dssim_target - 0.004).abs() < 1e-9);
        assert_eq!(dssim_cfg.target_size_kb, None);
    }
}
