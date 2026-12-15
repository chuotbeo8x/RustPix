use crate::config::{AppConfig, HttpApiConfig, OutputFormat};
use crate::processor::{self, collect_image_files, process_single_image, FileProcessResult};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tiny_http::{Header, Request, Response, Server, StatusCode};

const MAX_BODY_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Default)]
pub struct ApiStatus {
    pub active: bool,
    pub host: String,
    pub port: u16,
    pub url: String,
    pub request_count: usize,
    pub error: Option<String>,
}

struct ApiInner {
    stop_flag: Option<Arc<AtomicBool>>,
    worker: Option<JoinHandle<()>>,
    status: ApiStatus,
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
                    request_count: 0,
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

        let worker = std::thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match server.recv_timeout(Duration::from_millis(250)) {
                    Ok(Some(req)) => {
                        let cfg_snapshot = thread_cfg
                            .read()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        handle_request(req, &cfg_snapshot);

                        if let Ok(mut guard) = thread_inner.lock() {
                            guard.status.request_count += 1;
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
pub fn run_blocking_server(host: &str, port: u16, config: AppConfig) -> Result<(), String> {
    let bind_addr = format!("{host}:{port}");
    let server = Server::http(&bind_addr)
        .map_err(|e| format!("Failed to bind HTTP server at {bind_addr}: {e}"))?;

    println!("RustPix Local HTTP API listening at http://{bind_addr}");
    println!("Endpoints:");
    println!("  GET  /health");
    println!("  GET  /presets");
    println!("  POST /optimize[?format=webp|jpeg|png|auto|original&quality=80&max_width=1600&dssim=0.006&preset=web-blog]");
    println!("  POST /optimize-paths   (JSON: {{\"paths\": [\"...\"], \"preset\": \"...\"}})");

    loop {
        match server.recv_timeout(Duration::from_millis(500)) {
            Ok(Some(req)) => handle_request(req, &config),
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

fn cors_headers() -> Vec<Header> {
    vec![
        Header::from_bytes(&b"Access-Control-Allow-Origin"[..], &b"*"[..]).unwrap(),
        Header::from_bytes(&b"Access-Control-Allow-Methods"[..], &b"GET, POST, OPTIONS"[..]).unwrap(),
        Header::from_bytes(&b"Access-Control-Allow-Headers"[..], &b"Content-Type"[..]).unwrap(),
    ]
}

fn send_json(req: Request, status: u16, body: &str) {
    let mut resp = Response::from_data(body.as_bytes().to_vec())
        .with_status_code(StatusCode(status))
        .with_header(
            Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..])
                .unwrap(),
        );
    for h in cors_headers() {
        resp.add_header(h);
    }
    let _ = req.respond(resp);
}

fn parse_query_params(raw_url: &str) -> (&str, Vec<(String, String)>) {
    let Some((path, query)) = raw_url.split_once('?') else {
        return (raw_url, Vec::new());
    };
    let params = query
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            Some((k.to_ascii_lowercase(), v.to_string()))
        })
        .collect();
    (path, params)
}

fn apply_query_overrides(base: &AppConfig, params: &[(String, String)]) -> AppConfig {
    let mut cfg = base.clone();

    if let Some((_, preset_val)) = params.iter().find(|(k, _)| k == "preset") {
        cfg.apply_preset_by_id(preset_val);
    }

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
                cfg.crop_aspect = if v.trim().is_empty() { None } else { Some(v.clone()) };
            }
            "auto_trim" => {
                if v == "1" || v.eq_ignore_ascii_case("true") {
                    cfg.auto_trim = true;
                }
            }
            "target_kb" => {
                if let Ok(kb) = v.parse::<u32>() {
                    cfg.target_size_kb = if kb > 0 { Some(kb) } else { None };
                }
            }
            "bg_color" => {
                cfg.jpeg_bg_color = v.clone();
            }
            "dssim" => {
                if let Ok(d) = v.parse::<f64>() {
                    cfg.dssim_enabled = true;
                    cfg.dssim_target = d;
                }
            }
            "no_srgb" => {
                if v == "1" || v.eq_ignore_ascii_case("true") {
                    cfg.normalize_srgb = false;
                }
            }
            "preserve_copyright" => {
                if v == "1" || v.eq_ignore_ascii_case("true") {
                    cfg.preserve_copyright = true;
                }
            }
            _ => {}
        }
    }

    cfg.sanitized()
}

fn handle_request(mut req: Request, base_cfg: &AppConfig) {
    let method = req.method().as_str().to_string();
    let raw_url = req.url().to_string();
    let (path, params) = parse_query_params(&raw_url);

    if method == "OPTIONS" {
        let mut resp = Response::empty(StatusCode(204));
        for h in cors_headers() {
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
        });
        send_json(req, 200, &json.to_string());
        return;
    }

    if method == "GET" && path == "/presets" {
        let body = serde_json::to_string(&base_cfg.presets).unwrap_or_else(|_| "[]".to_string());
        send_json(req, 200, &body);
        return;
    }

    if method == "POST" && path == "/optimize" {
        let mut body = Vec::new();
        if let Err(e) = req.as_reader().take(MAX_BODY_BYTES).read_to_end(&mut body) {
            let err = serde_json::json!({ "error": format!("Failed to read body: {e}") });
            send_json(req, 400, &err.to_string());
            return;
        }
        if body.is_empty() {
            let err = serde_json::json!({ "error": "Empty request body; send raw image bytes" });
            send_json(req, 400, &err.to_string());
            return;
        }

        let effective_cfg = apply_query_overrides(base_cfg, &params);
        match processor::optimize_bytes_in_memory(&body, None, &effective_cfg) {
            Ok(res) => {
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
                        Header::from_bytes(
                            &b"X-RustPix-Content-Type"[..],
                            res.content_type.as_bytes(),
                        )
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
                        Header::from_bytes(
                            &b"X-RustPix-DSSIM"[..],
                            format!("{dssim:.6}").as_bytes(),
                        )
                        .unwrap(),
                    );
                }

                for h in cors_headers() {
                    resp.add_header(h);
                }
                let _ = req.respond(resp);
            }
            Err(e) => {
                let err = serde_json::json!({ "error": e });
                send_json(req, 422, &err.to_string());
            }
        }
        return;
    }

    if method == "POST" && path == "/optimize-paths" {
        let mut body = Vec::new();
        if let Err(e) = req.as_reader().take(MAX_BODY_BYTES).read_to_end(&mut body) {
            let err = serde_json::json!({ "error": format!("Failed to read body: {e}") });
            send_json(req, 400, &err.to_string());
            return;
        }
        let payload: OptimizePathsPayload = match serde_json::from_slice(&body) {
            Ok(p) => p,
            Err(e) => {
                let err = serde_json::json!({ "error": format!("Invalid JSON payload: {e}") });
                send_json(req, 400, &err.to_string());
                return;
            }
        };

        let mut cfg = base_cfg.clone();
        if let Some(ref preset_id) = payload.preset {
            cfg.apply_preset_by_id(preset_id);
        }
        let clean_cfg = cfg.sanitized();

        let started = Instant::now();
        let files = collect_image_files(&payload.paths);
        let results: Vec<FileProcessResult> = files
            .par_iter()
            .map(|p| process_single_image(p, &clean_cfg))
            .collect();

        let total_orig: u64 = results.iter().map(|r| r.original_size).sum();
        let total_new: u64 = results.iter().map(|r| r.new_size).sum();
        let saved_bytes = total_orig as i64 - total_new as i64;
        let saved_pct = if total_orig > 0 {
            (saved_bytes as f64 / total_orig as f64) * 100.0
        } else {
            0.0
        };

        let resp_json = serde_json::json!({
            "summary": {
                "total_files": results.len(),
                "total_original_size": total_orig,
                "total_new_size": total_new,
                "total_saved_bytes": saved_bytes,
                "total_saved_percent": saved_pct,
                "elapsed_ms": started.elapsed().as_millis(),
            },
            "results": results,
        });
        send_json(req, 200, &resp_json.to_string());
        return;
    }

    let err = serde_json::json!({ "error": "Not found" });
    send_json(req, 404, &err.to_string());
}
