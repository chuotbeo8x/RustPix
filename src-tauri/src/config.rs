use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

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
}

impl Default for WatchFolderConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            folder_path: None,
            recursive: true,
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PresetSettings {
    pub output_format: OutputFormat,
    pub quality: u8,
    pub max_width: Option<u32>,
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
        Self {
            output_format: self.output_format,
            quality: self.quality.clamp(1, 100),
            max_width: self.max_width.filter(|&w| w > 0),
            overwrite_original: self.overwrite_original,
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
                overwrite_original: false,
                png_preset: 2,
                normalize_srgb: true,
                preserve_copyright: false,
                dssim_enabled: true,
                dssim_target: 0.006,
                srcset_enabled: true,
                srcset_widths: vec![480, 768, 1200],
                watermark: WatermarkConfig::default(),
            },
        },
        PresetItem {
            id: "email".to_string(),
            name: "Email".to_string(),
            description: "JPEG MozJPEG 72% + tối đa 1200px, dung lượng siêu nhẹ để gửi mail".to_string(),
            builtin: true,
            settings: PresetSettings {
                output_format: OutputFormat::Jpeg,
                quality: 72,
                max_width: Some(1200),
                overwrite_original: false,
                png_preset: 2,
                normalize_srgb: true,
                preserve_copyright: false,
                dssim_enabled: false,
                dssim_target: 0.006,
                srcset_enabled: false,
                srcset_widths: vec![480, 768, 1200],
                watermark: WatermarkConfig::default(),
            },
        },
        PresetItem {
            id: "archive".to_string(),
            name: "Lưu trữ".to_string(),
            description: "Giữ định dạng & kích thước gốc, DSSIM 0.002 bảo toàn tối đa chi tiết".to_string(),
            builtin: true,
            settings: PresetSettings {
                output_format: OutputFormat::Original,
                quality: 92,
                max_width: None,
                overwrite_original: false,
                png_preset: 4,
                normalize_srgb: true,
                preserve_copyright: true,
                dssim_enabled: true,
                dssim_target: 0.002,
                srcset_enabled: false,
                srcset_widths: vec![480, 768, 1200],
                watermark: WatermarkConfig::default(),
            },
        },
    ]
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
}

impl Default for HttpApiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: "127.0.0.1".to_string(),
            port: 3845,
        }
    }
}

impl HttpApiConfig {
    pub fn sanitized(&self) -> Self {
        let host = self.host.trim();
        let clean_host = if host.is_empty() {
            "127.0.0.1".to_string()
        } else {
            host.to_string()
        };
        let clean_port = if self.port < 1024 { 3845 } else { self.port };
        Self {
            enabled: self.enabled,
            host: clean_host,
            port: clean_port,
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
    // Desktop behavior & appearance
    pub minimize_to_tray: bool,
    pub theme: ThemeMode,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            output_format: OutputFormat::Original,
            quality: 80,
            max_width: None,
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

        Self {
            output_format: self.output_format,
            quality: self.quality.clamp(1, 100),
            max_width: self.max_width.filter(|&w| w > 0),
            overwrite_original: self.overwrite_original,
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
        }
    }

    /// Applies a preset matched by ID or case-insensitive name onto this config.
    pub fn apply_preset_by_id(&mut self, id_or_name: &str) -> bool {
        let needle = id_or_name.trim().to_lowercase();
        let found = self.presets.iter().find(|p| {
            p.id.to_lowercase() == needle || p.name.to_lowercase() == needle
        });
        let Some(preset) = found.cloned() else {
            return false;
        };

        let s = preset.settings.sanitized();
        self.output_format = s.output_format;
        self.quality = s.quality;
        self.max_width = s.max_width;
        self.overwrite_original = s.overwrite_original;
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
}

/// Resolves the portable application directory (`std::env::current_exe().parent()`).
pub fn portable_app_dir() -> Result<PathBuf, String> {
    let exe_path = std::env::current_exe()
        .map_err(|e| format!("Failed to resolve current executable path: {e}"))?;
    exe_path
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "Current executable has no parent directory".to_string())
}

/// Resolves the portable `config.json` path inside the executable's directory.
pub fn portable_config_path() -> Result<PathBuf, String> {
    Ok(portable_app_dir()?.join("config.json"))
}

/// Loads `config.json` from the executable directory, or initializes it with defaults.
/// If the directory is read-only, falls back gracefully to the in-memory default config.
pub fn load_or_init_config() -> Result<(AppConfig, PathBuf), String> {
    let path = portable_config_path()?;

    if path.exists() {
        let raw = fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        let parsed = serde_json::from_str::<AppConfig>(&raw)
            .unwrap_or_default()
            .sanitized();
        return Ok((parsed, path));
    }

    let default_cfg = AppConfig::default();
    if let Ok(json) = serde_json::to_string_pretty(&default_cfg) {
        let _ = fs::write(&path, json);
    }

    Ok((default_cfg, path))
}

/// Persists configuration atomically next to the executable.
pub fn save_config_to_disk(config: &AppConfig) -> Result<PathBuf, String> {
    let path = portable_config_path()?;
    let clean = config.sanitized();
    let json = serde_json::to_string_pretty(&clean)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;

    let tmp_path = path.with_extension("json.tmp");
    if fs::write(&tmp_path, &json).is_ok() {
        if fs::rename(&tmp_path, &path).is_ok() {
            return Ok(path);
        }
        let _ = fs::remove_file(&tmp_path);
    }

    fs::write(&path, json).map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitized_clamps_values_and_keeps_builtin_presets() {
        let mut cfg = AppConfig::default();
        cfg.quality = 250;
        cfg.png_preset = 99;
        cfg.dssim_target = 5.0;
        cfg.http_api.port = 80;
        cfg.presets.clear();

        let clean = cfg.sanitized();
        assert_eq!(clean.quality, 100);
        assert_eq!(clean.png_preset, 6);
        assert!((clean.dssim_target - 0.05).abs() < 1e-9);
        assert_eq!(clean.http_api.port, 3845);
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
        cfg.output_dir = Some("   ".to_string());
        assert_eq!(cfg.sanitized().output_dir, None);

        let raw = r#"{"theme":"light","output_dir":" D:\\out "}"#;
        let parsed: AppConfig = serde_json::from_str(raw).unwrap();
        let clean = parsed.sanitized();
        assert_eq!(clean.theme, ThemeMode::Light);
        assert_eq!(clean.output_dir.as_deref(), Some(r"D:\out"));
    }
}
