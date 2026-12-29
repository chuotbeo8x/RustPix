use crate::config::{
    effective_dedicated_output_dir, write_bytes_atomic_raw, AppConfig, OutputMode,
    DEFAULT_DEDICATED_OUTPUT_DIR_NAME,
};
use crate::processor::ScannedImageItem;
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use walkdir::WalkDir;

pub const OUTPUT_SUBDIR: &str = "rustpix_output";

struct SharedWriteRegistry {
    active: Mutex<HashSet<String>>,
    cv: Condvar,
}

impl SharedWriteRegistry {
    fn new() -> Self {
        Self {
            active: Mutex::new(HashSet::new()),
            cv: Condvar::new(),
        }
    }

    fn key_for(path: &Path) -> String {
        let resolved = if path.exists() {
            normalize_compare_path(path)
        } else if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
            normalize_compare_path(parent).join(name)
        } else {
            normalize_compare_path(path)
        };
        #[cfg(windows)]
        {
            resolved.to_string_lossy().to_ascii_lowercase()
        }
        #[cfg(not(windows))]
        {
            resolved.to_string_lossy().into_owned()
        }
    }
}

static WRITE_REGISTRY: OnceLock<SharedWriteRegistry> = OnceLock::new();

pub(crate) struct WriteLease {
    key: String,
    registry: &'static SharedWriteRegistry,
}

impl Drop for WriteLease {
    fn drop(&mut self) {
        let mut guard = self
            .registry
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.remove(&self.key);
        self.registry.cv.notify_all();
    }
}

/// Acquires a process-wide per-path write lock so concurrent Batch GUI, Watch Folder,
/// and HTTP API tasks never race while writing the same output path.
pub(crate) fn acquire_output_write_lock(path: &Path) -> WriteLease {
    let registry = WRITE_REGISTRY.get_or_init(SharedWriteRegistry::new);
    let key = SharedWriteRegistry::key_for(path);
    let mut guard = registry.active.lock().unwrap_or_else(|e| e.into_inner());
    while guard.contains(&key) {
        guard = registry.cv.wait(guard).unwrap_or_else(|e| e.into_inner());
    }
    guard.insert(key.clone());
    WriteLease { key, registry }
}

/// Checks whether a file path has a supported image extension.
pub fn is_supported_image(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg"
            | "jpeg"
            | "png"
            | "webp"
            | "avif"
            | "heic"
            | "heif"
            | "bmp"
            | "tif"
            | "tiff"
            | "gif"
            | "svg"
    )
}

pub(crate) fn guess_format_label_from_ext(path: &Path) -> String {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => "JPEG".to_string(),
        Some("png") => "PNG".to_string(),
        Some("webp") => "WEBP".to_string(),
        Some("avif") => "AVIF".to_string(),
        Some("heic" | "heif") => "HEIC".to_string(),
        Some("gif") => "GIF".to_string(),
        Some("svg") => "SVG".to_string(),
        Some("bmp") => "BMP".to_string(),
        Some("tif" | "tiff") => "TIFF".to_string(),
        _ => "IMAGE".to_string(),
    }
}

pub fn normalize_compare_path(path: &Path) -> PathBuf {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = resolved.to_string_lossy();
    if let Some(stripped) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{stripped}"))
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        resolved
    }
}

pub(crate) fn paths_refer_same(a: &Path, b: &Path) -> bool {
    let pa = normalize_compare_path(a);
    let pb = normalize_compare_path(b);
    #[cfg(windows)]
    {
        pa.to_string_lossy()
            .eq_ignore_ascii_case(&pb.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        pa == pb
    }
}

pub fn is_same_or_inside(path: &Path, dir: &Path) -> bool {
    let p = normalize_compare_path(path);
    let d = normalize_compare_path(dir);
    #[cfg(windows)]
    {
        let ps = p.to_string_lossy().to_ascii_lowercase();
        let ds = d.to_string_lossy().to_ascii_lowercase();
        let ds_trimmed = ds.trim_end_matches(['\\', '/']);
        if ps == ds_trimmed {
            return true;
        }
        ps.starts_with(&format!("{ds_trimmed}\\")) || ps.starts_with(&format!("{ds_trimmed}/"))
    }
    #[cfg(not(windows))]
    {
        p == d || p.starts_with(&d)
    }
}

pub fn is_excluded_output_dir_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == OUTPUT_SUBDIR
        || lower == "rustpix_favicons"
        || lower == DEFAULT_DEDICATED_OUTPUT_DIR_NAME.to_ascii_lowercase()
        || lower.ends_with("_optimized")
}

/// Strips root prefixes, drive letters, `.`, and `..` from untrusted relative paths.
pub fn sanitize_rel_dir(raw: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for comp in raw.components() {
        if let Component::Normal(seg) = comp {
            if !seg.is_empty() {
                clean.push(seg);
            }
        }
    }
    clean
}

/// Writes `<stem>.<ext>` into `dir`, adding `-2`, `-3`, ... when that name is taken.
/// Never replaces a file that already exists.
pub(crate) fn write_new_file(
    dir: &Path,
    stem: &str,
    ext: &str,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
    for index in 1..10_000 {
        let name = if index == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{index}.{ext}")
        };
        let target = dir.join(name);
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Failed to create {}: {e}", target.display())),
        };
        if let Err(e) = file.write_all(bytes) {
            drop(file);
            let _ = fs::remove_file(&target);
            return Err(format!("Failed to write {}: {e}", target.display()));
        }
        return Ok(target);
    }
    Err(format!(
        "Too many copies of {stem}.{ext} in {}",
        dir.display()
    ))
}

/// Atomically writes bytes to `path` via a unique sibling temp file and replace-in-place rename.
/// Never deletes the existing target file prior to rename.
pub fn write_file_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_bytes_atomic_raw(path, bytes)
}

/// Thread-safe collision-preventing output path allocator for concurrent batches & srcset outputs.
#[derive(Default)]
pub struct OutputPathAllocator {
    reserved: Mutex<HashSet<String>>,
}

impl OutputPathAllocator {
    pub fn new() -> Self {
        Self::default()
    }

    fn key_for(path: &Path) -> String {
        let norm = normalize_compare_path(path);
        #[cfg(windows)]
        {
            norm.to_string_lossy().to_ascii_lowercase()
        }
        #[cfg(not(windows))]
        {
            norm.to_string_lossy().into_owned()
        }
    }

    /// Reserves a destination file path, preventing overwriting source inputs or colliding with
    /// another output already reserved in the same batch (case-insensitive on Windows).
    pub fn allocate(&self, desired: PathBuf, input_path: &Path, allow_overwrite: bool) -> PathBuf {
        let mut guard = self.reserved.lock().unwrap_or_else(|e| e.into_inner());
        let desired_key = Self::key_for(&desired);

        if allow_overwrite && paths_refer_same(&desired, input_path) {
            guard.insert(desired_key);
            return desired;
        }

        if !paths_refer_same(&desired, input_path) && !guard.contains(&desired_key) {
            guard.insert(desired_key);
            return desired;
        }

        let parent = desired.parent().unwrap_or_else(|| Path::new("."));
        let stem = desired
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("image");
        let ext = desired.extension().and_then(|e| e.to_str()).unwrap_or("");
        let suffix_ext = if ext.is_empty() {
            String::new()
        } else {
            format!(".{ext}")
        };

        let first = parent.join(format!("{stem}-opt{suffix_ext}"));
        let first_key = Self::key_for(&first);
        if !paths_refer_same(&first, input_path) && !guard.contains(&first_key) && !first.exists() {
            guard.insert(first_key);
            return first;
        }

        for idx in 2..10_000 {
            let numbered = parent.join(format!("{stem}-opt-{idx}{suffix_ext}"));
            let key = Self::key_for(&numbered);
            if !paths_refer_same(&numbered, input_path)
                && !guard.contains(&key)
                && !numbered.exists()
            {
                guard.insert(key);
                return numbered;
            }
        }

        guard.insert(first_key);
        first
    }
}

pub(crate) fn resolve_output_dir(
    input_path: &Path,
    options: &AppConfig,
    rel_dir: Option<&Path>,
    source_root: Option<&Path>,
) -> Result<PathBuf, String> {
    let parent = input_path
        .parent()
        .ok_or_else(|| format!("Invalid file path (no parent): {}", input_path.display()))?;

    let mode = if options.overwrite_original || options.output_mode == OutputMode::Overwrite {
        OutputMode::Overwrite
    } else {
        options.output_mode
    };

    let dir = match mode {
        OutputMode::Overwrite => return Ok(parent.to_path_buf()),
        OutputMode::Dedicated => {
            let mut base = effective_dedicated_output_dir(options);
            if options.preserve_folder_structure {
                if let Some(rel) = rel_dir {
                    let safe_rel = sanitize_rel_dir(rel);
                    if !safe_rel.as_os_str().is_empty() {
                        base = base.join(safe_rel);
                    }
                }
            }
            base
        }
        OutputMode::Sibling => {
            if let Some(root) = source_root {
                let root_name = root
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("images");
                let sibling_base = if let Some(root_parent) = root.parent() {
                    root_parent.join(format!("{root_name}_optimized"))
                } else {
                    root.join(format!("{root_name}_optimized"))
                };
                let sub = parent
                    .strip_prefix(root)
                    .ok()
                    .map(sanitize_rel_dir)
                    .filter(|r| !r.as_os_str().is_empty());
                if options.preserve_folder_structure {
                    match sub {
                        Some(s) => sibling_base.join(s),
                        None => sibling_base,
                    }
                } else {
                    sibling_base
                }
            } else {
                parent.join(OUTPUT_SUBDIR)
            }
        }
    };

    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create output directory {}: {e}", dir.display()))?;
    Ok(dir)
}

pub(crate) fn format_output_stem(pattern: &str, stem: &str, w: u32, h: u32, ext: &str) -> String {
    let raw = if pattern.trim().is_empty() {
        stem.to_string()
    } else {
        pattern
            .replace("{name}", stem)
            .replace("{w}", &w.to_string())
            .replace("{h}", &h.to_string())
            .replace("{fmt}", ext)
    };
    let sanitized: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let trimmed = sanitized.trim();
    if trimmed.is_empty() {
        stem.to_string()
    } else {
        trimmed.to_string()
    }
}

/// Scans files and folders recursively without writing anything to disk.
/// Excludes `rustpix_output`, `rustpix_favicons`, `RustPix_Output`, `*_optimized`, and any active `exclude_dir`.
pub fn collect_scanned_images(
    input_paths: &[String],
    exclude_dir: Option<&Path>,
) -> Vec<ScannedImageItem> {
    let mut seen = HashSet::new();
    let mut items = Vec::new();

    for raw in input_paths {
        let path = PathBuf::from(raw);
        if path.is_file() {
            if let Some(ex) = exclude_dir {
                if is_same_or_inside(&path, ex) {
                    continue;
                }
            }
            if is_supported_image(&path) && seen.insert(normalize_compare_path(&path)) {
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image")
                    .to_string();
                let original_size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                items.push(ScannedImageItem {
                    file_name,
                    input_path: path.to_string_lossy().to_string(),
                    original_size,
                    original_format: guess_format_label_from_ext(&path),
                    rel_dir: None,
                    source_root: None,
                });
            }
        } else if path.is_dir() {
            if let Some(ex) = exclude_dir {
                if is_same_or_inside(&path, ex) {
                    continue;
                }
            }
            let root_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .map(PathBuf::from);
            let root_str = path.to_string_lossy().to_string();

            let walker = WalkDir::new(&path)
                .follow_links(false)
                .into_iter()
                .filter_entry(|entry| {
                    if entry.file_type().is_dir() {
                        let name = entry.file_name().to_string_lossy();
                        if is_excluded_output_dir_name(&name) {
                            return false;
                        }
                        if let Some(ex) = exclude_dir {
                            if is_same_or_inside(entry.path(), ex) {
                                return false;
                            }
                        }
                        true
                    } else {
                        true
                    }
                });

            for entry in walker.flatten() {
                let p = entry.path();
                if entry.file_type().is_file() && is_supported_image(p) {
                    let key = normalize_compare_path(p);
                    if seen.insert(key) {
                        let sub_rel = p
                            .parent()
                            .and_then(|par| par.strip_prefix(&path).ok())
                            .filter(|r| !r.as_os_str().is_empty())
                            .map(|r| r.to_path_buf());
                        let combined_rel = match (&root_name, &sub_rel) {
                            (Some(rn), Some(sr)) => Some(rn.join(sr)),
                            (Some(rn), None) => Some(rn.clone()),
                            (None, Some(sr)) => Some(sr.clone()),
                            (None, None) => None,
                        };
                        let file_name = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image")
                            .to_string();
                        let original_size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                        items.push(ScannedImageItem {
                            file_name,
                            input_path: p.to_string_lossy().to_string(),
                            original_size,
                            original_format: guess_format_label_from_ext(p),
                            rel_dir: combined_rel
                                .map(|r| sanitize_rel_dir(&r).to_string_lossy().to_string()),
                            source_root: Some(root_str.clone()),
                        });
                    }
                }
            }
        }
    }

    items
}
