use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

pub const DEFAULT_DEDICATED_OUTPUT_DIR_NAME: &str = "RustPix_Output";

static CONFIG_IO_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static TMP_COUNTER: AtomicU64 = AtomicU64::new(1);

fn config_io_lock() -> &'static Mutex<()> {
    CONFIG_IO_LOCK.get_or_init(|| Mutex::new(()))
}

/// Cryptographically random 256-bit Bearer token rendered as 64 lowercase hex chars.
pub fn generate_api_token() -> String {
    let mut buf = [0u8; 32];
    if getrandom::getrandom(&mut buf).is_err() {
        // Fallback entropy using process + monotonic nanos if OS CSPRNG temporarily fails
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let ctr = TMP_COUNTER.fetch_add(1, Ordering::Relaxed) as u128;
        let pid = std::process::id() as u128;
        let mix = nanos ^ (ctr << 64) ^ (pid << 32);
        buf[..16].copy_from_slice(&mix.to_le_bytes());
        buf[16..].copy_from_slice(&(!mix).to_be_bytes());
    }
    let mut out = String::with_capacity(64);
    for b in buf {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Constant-time string equality comparison to avoid timing side channels on Bearer tokens.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let ba = a.as_bytes();
    let bb = b.as_bytes();
    if ba.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ba.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn is_loopback_host(host: &str) -> bool {
    matches!(
        host.trim().to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "::1" | "[::1]"
    )
}

#[cfg(windows)]
pub(crate) fn atomic_replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(
            lpExistingFileName: *const u16,
            lpNewFileName: *const u16,
            dwFlags: u32,
        ) -> i32;
    }

    let src_wide: Vec<u16> = src.as_os_str().encode_wide().chain(Some(0)).collect();
    let dst_wide: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
    let ok = unsafe {
        MoveFileExW(
            src_wide.as_ptr(),
            dst_wide.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(windows))]
pub(crate) fn atomic_replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::rename(src, dst)
}

pub(crate) fn write_bytes_atomic_raw(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
    }
    let pid = std::process::id();
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("rustpix");
    let tmp_path = path.with_file_name(format!(".{file_name}.{pid}.{seq}.rustpix.tmp"));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "Failed to write temp file {}: {err}",
            tmp_path.display()
        ));
    }

    if let Err(err) = atomic_replace_file(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "Failed to atomically replace {}: {err}",
            path.display()
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputMode {
    #[default]
    Dedicated,
    Sibling,
    Overwrite,
}

/// Target output format chosen by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Original,
    Auto,
    Jpeg,
    Png,
    Webp,
    Avif,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LanguageMode {
    #[default]
    Auto,
    Vi,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ResizeMode {
    #[default]
    Fit,
    LongestEdge,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageStats {
    pub total_images: u64,
    pub total_original_bytes: u64,
    pub total_saved_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WatermarkMode {
    #[default]
    Text,
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WatermarkPosition {
    #[default]
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft,
    Center,
    Tile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WatermarkConfig {
    pub enabled: bool,
    pub mode: WatermarkMode,
    pub text: String,
    pub image_path: Option<String>,
    pub position: WatermarkPosition,
    pub opacity: u8,
    pub scale_percent: u8,
    pub margin_px: u32,
}

impl Default for WatermarkConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: WatermarkMode::Text,
            text: "© RustPix".to_string(),
            image_path: None,
            position: WatermarkPosition::BottomRight,
            opacity: 45,
            scale_percent: 18,
            margin_px: 24,
        }
    }
}

impl WatermarkConfig {
    pub fn sanitized(&self) -> Self {
        Self {
            enabled: self.enabled,
            mode: self.mode,
            text: self.text.clone(),
            image_path: self
                .image_path
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            position: self.position,
            opacity: self.opacity.clamp(1, 100),
            scale_percent: self.scale_percent.clamp(5, 50),
            margin_px: self.margin_px.clamp(0, 200),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WatchFolderConfig {
    pub enabled: bool,
    pub folder_path: Option<String>,
    pub recursive: bool,
    pub preset_id: Option<String>,
    pub output_dir: Option<String>,
}

impl Default for WatchFolderConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            folder_path: None,
            recursive: true,
            preset_id: None,
            output_dir: None,
        }
    }
}

impl WatchFolderConfig {
    pub fn sanitized(&self) -> Self {
        Self {
            enabled: self.enabled,
            folder_path: self
                .folder_path
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            recursive: self.recursive,
            preset_id: self
                .preset_id
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            output_dir: self
                .output_dir
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
        }
    }
}

fn sanitize_rotate_deg(deg: u16) -> u16 {
    match deg % 360 {
        90 | 180 | 270 => deg % 360,
        _ => 0,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PresetSettings {
    pub output_format: OutputFormat,
    pub quality: u8,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub resize_mode: ResizeMode,
    pub crop_aspect: Option<String>,
    pub auto_trim: bool,
    pub rotate_deg: u16,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub target_size_kb: Option<u32>,
    pub jpeg_bg_color: String,
    pub rename_pattern: String,
    pub preserve_folder_structure: bool,
    pub output_mode: Option<OutputMode>,
    pub overwrite_original: bool,
    pub png_preset: u8,
    pub normalize_srgb: bool,
    pub preserve_copyright: bool,
    pub dssim_enabled: bool,
    pub dssim_target: f64,
    pub srcset_enabled: bool,
    pub srcset_widths: Vec<u32>,
    pub watermark: WatermarkConfig,
}

impl Default for PresetSettings {
    fn default() -> Self {
        Self {
            output_format: OutputFormat::Original,
            quality: 80,
            max_width: None,
            max_height: None,
            resize_mode: ResizeMode::Fit,
            crop_aspect: None,
            auto_trim: false,
            rotate_deg: 0,
            flip_horizontal: false,
            flip_vertical: false,
            target_size_kb: None,
            jpeg_bg_color: "#FFFFFF".to_string(),
            rename_pattern: "{name}".to_string(),
            preserve_folder_structure: true,
            output_mode: None,
            overwrite_original: false,
            png_preset: 2,
            normalize_srgb: true,
            preserve_copyright: false,
            dssim_enabled: false,
            dssim_target: 0.006,
            srcset_enabled: false,
            srcset_widths: vec![480, 768, 1200],
            watermark: WatermarkConfig::default(),
        }
    }
}

impl PresetSettings {
    pub fn sanitized(&self) -> Self {
        let (output_mode, overwrite_original) =
            if self.output_mode == Some(OutputMode::Overwrite) || self.overwrite_original {
                (Some(OutputMode::Overwrite), true)
            } else {
                (self.output_mode, false)
            };
        Self {
            output_format: self.output_format,
            quality: self.quality.clamp(1, 100),
            max_width: self.max_width.filter(|&w| w > 0),
            max_height: self.max_height.filter(|&h| h > 0),
            resize_mode: self.resize_mode,
            crop_aspect: sanitize_crop_aspect(self.crop_aspect.as_deref()),
            auto_trim: self.auto_trim,
            rotate_deg: sanitize_rotate_deg(self.rotate_deg),
            flip_horizontal: self.flip_horizontal,
            flip_vertical: self.flip_vertical,
            target_size_kb: self.target_size_kb.filter(|&v| v > 0),
            jpeg_bg_color: sanitize_hex_color(&self.jpeg_bg_color),
            rename_pattern: sanitize_rename_pattern(&self.rename_pattern),
            preserve_folder_structure: self.preserve_folder_structure,
            output_mode,
            overwrite_original,
            png_preset: self.png_preset.clamp(0, 6),
            normalize_srgb: self.normalize_srgb,
            preserve_copyright: self.preserve_copyright,
            dssim_enabled: self.dssim_enabled,
            dssim_target: sanitize_dssim(self.dssim_target),
            srcset_enabled: self.srcset_enabled,
            srcset_widths: sanitize_widths(&self.srcset_widths),
            watermark: self.watermark.sanitized(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PresetItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub builtin: bool,
    pub settings: PresetSettings,
}

impl Default for PresetItem {
    fn default() -> Self {
        Self {
            id: "custom".to_string(),
            name: "Custom".to_string(),
            description: String::new(),
            builtin: false,
            settings: PresetSettings::default(),
        }
    }
}

pub fn default_presets() -> Vec<PresetItem> {
    vec![
        PresetItem {
            id: "web-blog".to_string(),
            name: "Web Blog".to_string(),
            description: "WebP + DSSIM 0.006 + srcset 480/768/1200 + tối đa 1600px".to_string(),
            builtin: true,
            settings: PresetSettings {
                output_format: OutputFormat::Webp,
                quality: 80,
                max_width: Some(1600),
                dssim_enabled: true,
                dssim_target: 0.006,
                srcset_enabled: true,
                srcset_widths: vec![480, 768, 1200],
                ..PresetSettings::default()
            },
        },
        PresetItem {
            id: "email".to_string(),
            name: "Email".to_string(),
            description: "JPEG MozJPEG 72% + tối đa 1200px, dung lượng siêu nhẹ để gửi mail"
                .to_string(),
            builtin: true,
            settings: PresetSettings {
                output_format: OutputFormat::Jpeg,
                quality: 72,
                max_width: Some(1200),
                ..PresetSettings::default()
            },
        },
        PresetItem {
            id: "archive".to_string(),
            name: "Lưu trữ".to_string(),
            description: "Giữ định dạng & kích thước gốc, DSSIM 0.002 bảo toàn tối đa chi tiết"
                .to_string(),
            builtin: true,
            settings: PresetSettings {
                output_format: OutputFormat::Original,
                quality: 92,
                png_preset: 4,
                preserve_copyright: true,
                dssim_enabled: true,
                dssim_target: 0.002,
                ..PresetSettings::default()
            },
        },
    ]
}

fn sanitize_crop_aspect(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (w_str, h_str) = trimmed.split_once(':')?;
    let w: u32 = w_str.trim().parse().ok()?;
    let h: u32 = h_str.trim().parse().ok()?;
    if w > 0 && h > 0 {
        Some(format!("{w}:{h}"))
    } else {
        None
    }
}

fn sanitize_hex_color(raw: &str) -> String {
    let s = raw.trim().trim_start_matches('#');
    if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", s.to_ascii_uppercase())
    } else {
        "#FFFFFF".to_string()
    }
}

fn sanitize_rename_pattern(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "{name}".to_string()
    } else {
        trimmed.to_string()
    }
}

fn sanitize_widths(widths: &[u32]) -> Vec<u32> {
    let mut out: Vec<u32> = widths
        .iter()
        .copied()
        .filter(|&w| w > 0 && w <= 16384)
        .collect();
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        vec![480, 768, 1200]
    } else {
        out
    }
}

fn sanitize_dssim(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0005, 0.05)
    } else {
        0.006
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HttpApiConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub api_token: String,
    pub allow_paths_endpoint: bool,
    pub default_preset_id: Option<String>,
}

impl Default for HttpApiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: "127.0.0.1".to_string(),
            port: 3845,
            api_token: generate_api_token(),
            allow_paths_endpoint: false,
            default_preset_id: None,
        }
    }
}

impl HttpApiConfig {
    pub fn sanitized(&self) -> Self {
        let host = self.host.trim();
        let clean_host = if !host.is_empty() && is_loopback_host(host) {
            host.to_string()
        } else {
            "127.0.0.1".to_string()
        };
        let clean_port = if self.port < 1024 { 3845 } else { self.port };
        Self {
            enabled: self.enabled,
            host: clean_host,
            port: clean_port,
            api_token: self.api_token.trim().to_string(),
            allow_paths_endpoint: self.allow_paths_endpoint,
            default_preset_id: self
                .default_preset_id
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
        }
    }
}

/// 100% Portable application configuration stored in `config.json`
/// right next to the running executable (`std::env::current_exe()`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub output_format: OutputFormat,
    pub quality: u8,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub resize_mode: ResizeMode,
    pub crop_aspect: Option<String>,
    pub auto_trim: bool,
    pub rotate_deg: u16,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub target_size_kb: Option<u32>,
    pub jpeg_bg_color: String,
    pub rename_pattern: String,
    pub preserve_folder_structure: bool,
    pub output_mode: OutputMode,
    pub overwrite_original: bool,
    pub output_dir: Option<String>,
    pub png_preset: u8,
    // Milestone 2 options
    pub normalize_srgb: bool,
    pub preserve_copyright: bool,
    pub dssim_enabled: bool,
    pub dssim_target: f64,
    pub srcset_enabled: bool,
    pub srcset_widths: Vec<u32>,
    pub watermark: WatermarkConfig,
    // Milestone 3 options
    pub watch_folder: WatchFolderConfig,
    pub active_preset_id: Option<String>,
    pub presets: Vec<PresetItem>,
    // Milestone 4 options
    pub http_api: HttpApiConfig,
    // Desktop behavior, appearance & lifetime usage stats
    pub minimize_to_tray: bool,
    pub theme: ThemeMode,
    pub language: LanguageMode,
    pub stats: UsageStats,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            output_format: OutputFormat::Original,
            quality: 80,
            max_width: None,
            max_height: None,
            resize_mode: ResizeMode::Fit,
            crop_aspect: None,
            auto_trim: false,
            rotate_deg: 0,
            flip_horizontal: false,
            flip_vertical: false,
            target_size_kb: None,
            jpeg_bg_color: "#FFFFFF".to_string(),
            rename_pattern: "{name}".to_string(),
            preserve_folder_structure: true,
            output_mode: OutputMode::Dedicated,
            overwrite_original: false,
            output_dir: None,
            png_preset: 2,
            normalize_srgb: true,
            preserve_copyright: false,
            dssim_enabled: false,
            dssim_target: 0.006,
            srcset_enabled: false,
            srcset_widths: vec![480, 768, 1200],
            watermark: WatermarkConfig::default(),
            watch_folder: WatchFolderConfig::default(),
            active_preset_id: None,
            presets: default_presets(),
            http_api: HttpApiConfig::default(),
            minimize_to_tray: true,
            theme: ThemeMode::System,
            language: LanguageMode::Auto,
            stats: UsageStats::default(),
        }
    }
}

impl AppConfig {
    /// Normalize bounds on numeric settings before saving or processing,
    /// ensuring built-in presets are always present.
    pub fn sanitized(&self) -> Self {
        let mut presets: Vec<PresetItem> = default_presets();
        for item in &self.presets {
            if !item.builtin && !presets.iter().any(|p| p.id == item.id) {
                presets.push(PresetItem {
                    id: item.id.clone(),
                    name: item.name.trim().to_string(),
                    description: item.description.trim().to_string(),
                    builtin: false,
                    settings: item.settings.sanitized(),
                });
            }
        }

        let (output_mode, overwrite_original) =
            if self.output_mode == OutputMode::Overwrite || self.overwrite_original {
                (OutputMode::Overwrite, true)
            } else {
                (self.output_mode, false)
            };

        Self {
            output_format: self.output_format,
            quality: self.quality.clamp(1, 100),
            max_width: self.max_width.filter(|&w| w > 0),
            max_height: self.max_height.filter(|&h| h > 0),
            resize_mode: self.resize_mode,
            crop_aspect: sanitize_crop_aspect(self.crop_aspect.as_deref()),
            auto_trim: self.auto_trim,
            rotate_deg: sanitize_rotate_deg(self.rotate_deg),
            flip_horizontal: self.flip_horizontal,
            flip_vertical: self.flip_vertical,
            target_size_kb: self.target_size_kb.filter(|&v| v > 0),
            jpeg_bg_color: sanitize_hex_color(&self.jpeg_bg_color),
            rename_pattern: sanitize_rename_pattern(&self.rename_pattern),
            preserve_folder_structure: self.preserve_folder_structure,
            output_mode,
            overwrite_original,
            output_dir: self
                .output_dir
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            png_preset: self.png_preset.clamp(0, 6),
            normalize_srgb: self.normalize_srgb,
            preserve_copyright: self.preserve_copyright,
            dssim_enabled: self.dssim_enabled,
            dssim_target: sanitize_dssim(self.dssim_target),
            srcset_enabled: self.srcset_enabled,
            srcset_widths: sanitize_widths(&self.srcset_widths),
            watermark: self.watermark.sanitized(),
            watch_folder: self.watch_folder.sanitized(),
            active_preset_id: self
                .active_preset_id
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            presets,
            http_api: self.http_api.sanitized(),
            minimize_to_tray: self.minimize_to_tray,
            theme: self.theme,
            language: self.language,
            stats: self.stats.clone(),
        }
    }

    /// Applies a preset matched by ID or case-insensitive name onto this config.
    pub fn apply_preset_by_id(&mut self, id_or_name: &str) -> bool {
        let needle = id_or_name.trim().to_lowercase();
        let found = self
            .presets
            .iter()
            .find(|p| p.id.to_lowercase() == needle || p.name.to_lowercase() == needle);
        let Some(preset) = found.cloned() else {
            return false;
        };

        let s = preset.settings.sanitized();
        self.output_format = s.output_format;
        self.quality = s.quality;
        self.max_width = s.max_width;
        self.max_height = s.max_height;
        self.resize_mode = s.resize_mode;
        self.crop_aspect = s.crop_aspect;
        self.auto_trim = s.auto_trim;
        self.rotate_deg = s.rotate_deg;
        self.flip_horizontal = s.flip_horizontal;
        self.flip_vertical = s.flip_vertical;
        self.target_size_kb = s.target_size_kb;
        self.jpeg_bg_color = s.jpeg_bg_color;
        self.rename_pattern = s.rename_pattern;
        self.preserve_folder_structure = s.preserve_folder_structure;
        if let Some(mode) = s.output_mode {
            self.output_mode = mode;
            self.overwrite_original = mode == OutputMode::Overwrite;
        } else {
            self.overwrite_original = s.overwrite_original;
            if s.overwrite_original {
                self.output_mode = OutputMode::Overwrite;
            } else if self.output_mode == OutputMode::Overwrite {
                self.output_mode = OutputMode::Dedicated;
            }
        }
        self.png_preset = s.png_preset;
        self.normalize_srgb = s.normalize_srgb;
        self.preserve_copyright = s.preserve_copyright;
        self.dssim_enabled = s.dssim_enabled;
        self.dssim_target = s.dssim_target;
        self.srcset_enabled = s.srcset_enabled;
        self.srcset_widths = s.srcset_widths;
        self.watermark = s.watermark;
        self.active_preset_id = Some(preset.id);
        true
    }

    /// Resolves the effective configuration for background Watch Folder jobs:
    /// uses the pinned `watch_folder.preset_id` if configured (falling back cleanly to Workspace
    /// settings if unset or missing), and applies any Watch-specific dedicated `output_dir`.
    pub fn resolve_for_watch(&self) -> Self {
        let mut cfg = self.sanitized();
        if let Some(pid) = cfg.watch_folder.preset_id.clone() {
            let _ = cfg.apply_preset_by_id(&pid);
        }
        if let Some(dir) = cfg.watch_folder.output_dir.clone() {
            cfg.output_dir = Some(dir);
            cfg.output_mode = OutputMode::Dedicated;
            cfg.overwrite_original = false;
        }
        cfg.sanitized()
    }

    /// Resolves the default configuration for incoming Local HTTP API requests:
    /// uses `http_api.default_preset_id` if configured (falling back cleanly if unset or missing).
    pub fn resolve_for_api(&self) -> Self {
        let mut cfg = self.sanitized();
        if let Some(pid) = cfg.http_api.default_preset_id.clone() {
            let _ = cfg.apply_preset_by_id(&pid);
        }
        cfg.sanitized()
    }

    /// Clean default config suitable for packaging in release archives: leaves `api_token`
    /// empty so each installation auto-generates its own unique token on first boot.
    pub fn default_for_package() -> Self {
        let mut cfg = Self::default();
        cfg.http_api.api_token.clear();
        cfg
    }
}

/// Home directory of the current user, used to place app data and results on macOS.
#[cfg(target_os = "macos")]
fn mac_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// Resolves the directory holding `config.json`, AI models and clipboard copies.
///
/// Windows and Linux stay portable: everything sits next to the executable. On macOS the
/// executable lives inside `RustPix.app`, which is replaced on every update and may be read-only,
/// so data goes to `~/Library/Application Support/com.rustpix.app` instead.
pub fn portable_app_dir() -> Result<PathBuf, String> {
    #[cfg(target_os = "macos")]
    if let Some(home) = mac_home_dir() {
        return Ok(home.join("Library/Application Support/com.rustpix.app"));
    }

    let exe_path = std::env::current_exe()
        .map_err(|e| format!("Failed to resolve current executable path: {e}"))?;
    exe_path
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "Current executable has no parent directory".to_string())
}

/// Resolves the `config.json` path inside [`portable_app_dir`].
pub fn portable_config_path() -> Result<PathBuf, String> {
    Ok(portable_app_dir()?.join("config.json"))
}

/// Resolves the default separated output directory: next to `RustPix.exe`, or in `~/Pictures` on macOS.
pub fn default_dedicated_output_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Some(home) = mac_home_dir() {
        return home
            .join("Pictures")
            .join(DEFAULT_DEDICATED_OUTPUT_DIR_NAME);
    }

    portable_app_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(DEFAULT_DEDICATED_OUTPUT_DIR_NAME)
}

/// Resolves the effective dedicated output directory (custom path if set, else `<portable_dir>/RustPix_Output`).
pub fn effective_dedicated_output_dir(cfg: &AppConfig) -> PathBuf {
    cfg.output_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_dedicated_output_dir)
}

fn read_config_unlocked(path: &Path) -> Result<Option<AppConfig>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let raw =
        fs::read_to_string(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    let trimmed = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let parsed = serde_json::from_str::<AppConfig>(trimmed)
        .unwrap_or_default()
        .sanitized();
    Ok(Some(parsed))
}

fn write_config_unlocked(path: &Path, cfg: &AppConfig) -> Result<AppConfig, String> {
    let mut clean = cfg.sanitized();
    if clean.http_api.api_token.is_empty() {
        clean.http_api.api_token = generate_api_token();
    }
    let json = serde_json::to_string_pretty(&clean)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;
    write_bytes_atomic_raw(path, json.as_bytes())?;
    Ok(clean)
}

pub fn load_or_init_config_at(path: &Path) -> Result<(AppConfig, PathBuf), String> {
    let _guard = config_io_lock().lock().unwrap_or_else(|e| e.into_inner());

    if let Some(mut parsed) = read_config_unlocked(path)? {
        if parsed.http_api.api_token.is_empty() {
            parsed.http_api.api_token = generate_api_token();
            let _ = write_config_unlocked(path, &parsed);
        }
        return Ok((parsed, path.to_path_buf()));
    }

    let default_cfg = AppConfig::default();
    let _ = write_config_unlocked(path, &default_cfg);
    Ok((default_cfg, path.to_path_buf()))
}

/// Loads `config.json` from the executable directory, or initializes it with defaults.
/// Strips any UTF-8 BOM and generates a per-install HTTP API token if missing/empty.
/// If the directory is read-only, falls back gracefully to the in-memory default config.
pub fn load_or_init_config() -> Result<(AppConfig, PathBuf), String> {
    let path = portable_config_path()?;
    load_or_init_config_at(&path)
}

/// Saves UI/user config while atomically preserving cumulative usage statistics and existing API token
/// (if caller omitted `api_token`) so background Watch/API jobs never lose stats updates.
pub fn save_config_preserving_stats_at(
    path: &Path,
    config: &AppConfig,
) -> Result<AppConfig, String> {
    let _guard = config_io_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut merged = config.sanitized();
    if let Ok(Some(disk_cfg)) = read_config_unlocked(path) {
        merged.stats = disk_cfg.stats;
        if merged.http_api.api_token.is_empty() && !disk_cfg.http_api.api_token.is_empty() {
            merged.http_api.api_token = disk_cfg.http_api.api_token;
        }
    }
    write_config_unlocked(path, &merged)
}

pub fn save_config_preserving_stats(config: &AppConfig) -> Result<AppConfig, String> {
    let path = portable_config_path()?;
    save_config_preserving_stats_at(&path, config)
}

pub fn record_usage_stats_at(
    path: &Path,
    count: u64,
    original_bytes: u64,
    saved_bytes: u64,
) -> UsageStats {
    let _guard = config_io_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut cfg = read_config_unlocked(path)
        .ok()
        .flatten()
        .unwrap_or_default();
    if cfg.http_api.api_token.is_empty() {
        cfg.http_api.api_token = generate_api_token();
    }
    cfg.stats.total_images = cfg.stats.total_images.saturating_add(count);
    cfg.stats.total_original_bytes = cfg
        .stats
        .total_original_bytes
        .saturating_add(original_bytes);
    cfg.stats.total_saved_bytes = cfg.stats.total_saved_bytes.saturating_add(saved_bytes);
    let updated = cfg.stats.clone();
    let _ = write_config_unlocked(path, &cfg);
    updated
}

/// Increments lifetime usage statistics in `config.json` and returns the updated totals.
pub fn record_usage_stats(count: u64, original_bytes: u64, saved_bytes: u64) -> UsageStats {
    let Ok(path) = portable_config_path() else {
        return UsageStats {
            total_images: count,
            total_original_bytes: original_bytes,
            total_saved_bytes: saved_bytes,
        };
    };
    record_usage_stats_at(&path, count, original_bytes, saved_bytes)
}

pub fn reset_usage_stats_on_disk() -> Result<UsageStats, String> {
    let path = portable_config_path()?;
    let _guard = config_io_lock().lock().unwrap_or_else(|e| e.into_inner());
    let mut cfg = read_config_unlocked(&path)?.unwrap_or_default();
    cfg.stats = UsageStats::default();
    let saved = write_config_unlocked(&path, &cfg)?;
    Ok(saved.stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_path(name: &str) -> PathBuf {
        let ctr = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir()
            .join(format!("rustpix_cfg_test_{}_{}", std::process::id(), ctr))
            .join(name)
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_data_and_output_live_outside_the_app_bundle() {
        let home = mac_home_dir().expect("HOME is set");
        let exe_dir = std::env::current_exe().unwrap();
        let exe_dir = exe_dir.parent().unwrap();

        let config = portable_config_path().unwrap();
        assert!(config.starts_with(home.join("Library/Application Support")));
        assert!(!config.starts_with(exe_dir));
        assert_eq!(
            default_dedicated_output_dir(),
            home.join("Pictures")
                .join(DEFAULT_DEDICATED_OUTPUT_DIR_NAME)
        );
    }

    #[test]
    fn sanitized_clamps_values_and_keeps_builtin_presets() {
        let mut cfg = AppConfig {
            quality: 250,
            png_preset: 99,
            dssim_target: 5.0,
            ..Default::default()
        };
        cfg.http_api.port = 80;
        cfg.http_api.host = "0.0.0.0".to_string();
        cfg.presets.clear();

        let clean = cfg.sanitized();
        assert_eq!(clean.quality, 100);
        assert_eq!(clean.png_preset, 6);
        assert!((clean.dssim_target - 0.05).abs() < 1e-9);
        assert_eq!(clean.http_api.port, 3845);
        assert_eq!(clean.http_api.host, "127.0.0.1");
        assert_eq!(clean.presets.len(), 3);
    }

    #[test]
    fn apply_preset_matches_id_or_name() {
        let mut cfg = AppConfig::default();
        assert!(cfg.apply_preset_by_id("web-blog"));
        assert_eq!(cfg.output_format, OutputFormat::Webp);
        assert!(cfg.dssim_enabled);
        assert!(cfg.apply_preset_by_id("Lưu trữ"));
        assert!(cfg.preserve_copyright);
        assert!(!cfg.apply_preset_by_id("nonexistent"));
    }

    #[test]
    fn theme_and_output_dir_roundtrip_and_sanitize() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.theme, ThemeMode::System);
        assert_eq!(cfg.language, LanguageMode::Auto);
        cfg.output_dir = Some("   ".to_string());
        assert_eq!(cfg.sanitized().output_dir, None);

        let raw = r#"{"theme":"light","language":"en","output_dir":" D:\\out ","crop_aspect":"16:9","jpeg_bg_color":"ff00aa","target_size_kb":0,"rotate_deg":90,"flip_horizontal":true}"#;
        let parsed: AppConfig = serde_json::from_str(raw).unwrap();
        let clean = parsed.sanitized();
        assert_eq!(clean.theme, ThemeMode::Light);
        assert_eq!(clean.language, LanguageMode::En);
        assert_eq!(clean.output_dir.as_deref(), Some(r"D:\out"));
        assert_eq!(clean.crop_aspect.as_deref(), Some("16:9"));
        assert_eq!(clean.jpeg_bg_color, "#FF00AA");
        assert_eq!(clean.target_size_kb, None);
        assert_eq!(clean.rotate_deg, 90);
        assert!(clean.flip_horizontal);
        assert!(!clean.flip_vertical);

        let mut bad_rot = clean.clone();
        bad_rot.rotate_deg = 45;
        assert_eq!(bad_rot.sanitized().rotate_deg, 0);
    }

    #[test]
    fn bom_stripped_and_empty_token_regenerated() {
        let path = temp_test_path("config.json");
        let pkg_cfg = AppConfig::default_for_package();
        assert!(pkg_cfg.http_api.api_token.is_empty());

        let json = serde_json::to_string_pretty(&pkg_cfg).unwrap();
        let with_bom = format!("\u{feff}{json}");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, with_bom).unwrap();

        let (loaded, _) = load_or_init_config_at(&path).unwrap();
        assert_eq!(loaded.http_api.api_token.len(), 64);
        assert!(!loaded.http_api.allow_paths_endpoint);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn save_config_preserving_stats_keeps_disk_stats_and_token() {
        let path = temp_test_path("config.json");
        let _ = load_or_init_config_at(&path).unwrap();
        let after = record_usage_stats_at(&path, 5, 10_000, 4_000);
        assert_eq!(after.total_images, 5);

        let mut incoming = AppConfig {
            quality: 68,
            stats: UsageStats::default(),
            ..Default::default()
        };
        incoming.http_api.api_token.clear();

        let saved = save_config_preserving_stats_at(&path, &incoming).unwrap();
        assert_eq!(saved.quality, 68);
        assert_eq!(saved.stats.total_images, 5);
        assert_eq!(saved.stats.total_saved_bytes, 4_000);
        assert_eq!(saved.http_api.api_token.len(), 64);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn concurrent_record_usage_stats_never_loses_updates() {
        let path = temp_test_path("config.json");
        let _ = load_or_init_config_at(&path).unwrap();

        let mut handles = Vec::new();
        for _ in 0..8 {
            let p = path.clone();
            handles.push(std::thread::spawn(move || {
                for _ in 0..10 {
                    record_usage_stats_at(&p, 1, 100, 40);
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let (final_cfg, _) = load_or_init_config_at(&path).unwrap();
        assert_eq!(final_cfg.stats.total_images, 80);
        assert_eq!(final_cfg.stats.total_original_bytes, 8000);
        assert_eq!(final_cfg.stats.total_saved_bytes, 3200);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn resolve_for_watch_and_api_use_pinned_preset_independently_of_workspace() {
        let cfg = AppConfig {
            output_format: OutputFormat::Avif,
            quality: 33,
            crop_aspect: Some("1:1".to_string()),
            auto_trim: true,
            output_mode: OutputMode::Overwrite,
            overwrite_original: true,
            watermark: WatermarkConfig {
                enabled: true,
                ..Default::default()
            },
            watch_folder: WatchFolderConfig {
                enabled: true,
                folder_path: Some("/tmp/watch".to_string()),
                recursive: true,
                preset_id: Some("email".to_string()),
                output_dir: Some("  /tmp/watch_out  ".to_string()),
            },
            http_api: HttpApiConfig {
                default_preset_id: Some("web-blog".to_string()),
                ..Default::default()
            },
            ..Default::default()
        };

        let watch_cfg = cfg.resolve_for_watch();
        assert_eq!(watch_cfg.output_format, OutputFormat::Jpeg);
        assert_eq!(watch_cfg.quality, 72);
        assert_eq!(watch_cfg.crop_aspect, None);
        assert!(!watch_cfg.auto_trim);
        assert!(!watch_cfg.watermark.enabled);
        assert_eq!(watch_cfg.output_mode, OutputMode::Dedicated);
        assert!(!watch_cfg.overwrite_original);
        assert_eq!(watch_cfg.output_dir.as_deref(), Some("/tmp/watch_out"));

        let api_cfg = cfg.resolve_for_api();
        assert_eq!(api_cfg.output_format, OutputFormat::Webp);
        assert!(api_cfg.dssim_enabled);
        assert!(api_cfg.srcset_enabled);
        assert_eq!(api_cfg.crop_aspect, None);
        assert!(!api_cfg.watermark.enabled);
    }

    #[test]
    fn resolve_for_watch_falls_back_cleanly_when_pinned_preset_missing() {
        let cfg = AppConfig {
            output_format: OutputFormat::Png,
            quality: 66,
            watch_folder: WatchFolderConfig {
                enabled: true,
                folder_path: Some("/tmp/watch".to_string()),
                recursive: true,
                preset_id: Some("deleted-custom-preset".to_string()),
                output_dir: None,
            },
            ..Default::default()
        };

        let watch_cfg = cfg.resolve_for_watch();
        assert_eq!(watch_cfg.output_format, OutputFormat::Png);
        assert_eq!(watch_cfg.quality, 66);
    }
}
