//! In-app updates.
//!
//! Every release carries `update.json` (version, plus name, size and SHA-256 of each download) and
//! `update.json.sig`, its Ed25519 signature. The app checks the signature first, then the hash of
//! the file it downloads, and only then swaps itself. The version is inside the signed file, so an
//! old release cannot be served as a new one.

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const REPO_URL: &str = "https://github.com/chuotbeo8x/RustPix";
/// Public half of the signing key, in PEM. `scripts/sign-update.mjs` uses the private half.
const PUBLIC_KEY_PEM: &str = include_str!("../update-key.pub");

const MANIFEST_NAME: &str = "update.json";
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// Gives up when no data arrives for this long.
const STALL_TIMEOUT: Duration = Duration::from_secs(45);
const PROBE_TIMEOUT: Duration = Duration::from_secs(60);

#[cfg(target_os = "macos")]
const PLATFORM: &str = "macos-universal";
#[cfg(windows)]
const PLATFORM: &str = "windows-x64";
#[cfg(not(any(windows, target_os = "macos")))]
const PLATFORM: &str = "linux-x64";

/// Files a portable update may replace. Settings, AI models and results are never in this list.
#[cfg(not(target_os = "macos"))]
const PORTABLE_EXE: &str = if cfg!(windows) {
    "RustPix.exe"
} else {
    "RustPix"
};
#[cfg(not(target_os = "macos"))]
const PORTABLE_DOCS: [&str; 5] = [
    "README-PORTABLE.txt",
    "LICENSE",
    "THIRD_PARTY_LICENSES.md",
    "THIRD_PARTY_NOTICES.txt",
    "PRIVACY.md",
];

/// Work folder next to the app, so that swapping files is a rename on the same disk.
const WORK_DIR: &str = ".rustpix-update";
const DOWNLOAD_FILE: &str = "download.part";
/// Written once the swap is done. Holds the new version.
const DONE_FILE: &str = "installed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateErrorCode {
    Offline,
    NotPublished,
    BadFile,
    NotWritable,
    MoveApp,
    Busy,
    Cancelled,
    Unsupported,
    Failed,
}

/// `code` picks the message shown to the user, `detail` is for the console.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateError {
    pub code: UpdateErrorCode,
    pub detail: String,
}

impl UpdateError {
    pub fn new(code: UpdateErrorCode, detail: impl std::fmt::Display) -> Self {
        Self {
            code,
            detail: detail.to_string(),
        }
    }
}

type UpdateResult<T> = Result<T, UpdateError>;

/// Shorthand for `map_err` on file operations.
fn failed(what: &'static str) -> impl FnOnce(std::io::Error) -> UpdateError {
    move |e| UpdateError::new(UpdateErrorCode::Failed, format!("{what}: {e}"))
}

#[derive(Debug, Clone, Deserialize)]
struct Manifest {
    version: String,
    files: BTreeMap<String, ManifestFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct ManifestFile {
    name: String,
    size: u64,
    sha256: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheck {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: u64,
}

struct Release {
    version: String,
    file: ManifestFile,
}

/// Remembers the release found by the last check and the update that is ready to install.
#[derive(Default)]
pub struct UpdateManager {
    release: Mutex<Option<Release>>,
    ready_version: Mutex<Option<String>>,
    working: AtomicBool,
    cancelled: AtomicBool,
}

struct WorkingGuard<'a>(&'a AtomicBool);

impl Drop for WorkingGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl UpdateManager {
    fn start_working(&self) -> UpdateResult<WorkingGuard<'_>> {
        if self.working.swap(true, Ordering::SeqCst) {
            return Err(UpdateError::new(
                UpdateErrorCode::Busy,
                "another update step is running",
            ));
        }
        Ok(WorkingGuard(&self.working))
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Asks GitHub for the newest release.
    pub fn check(&self) -> UpdateResult<UpdateCheck> {
        let _guard = self.start_working()?;
        let base = latest_url();
        let json = fetch_small(&format!("{base}/{MANIFEST_NAME}"))?;
        let signature = fetch_small(&format!("{base}/{MANIFEST_NAME}.sig"))?;
        let manifest = read_manifest(&json, &signature, &public_key_pem())?;

        let current = env!("CARGO_PKG_VERSION").to_string();
        let available = is_newer(&manifest.version, &current)?;
        let mut size = 0;
        let mut release = None;
        if available {
            let file = manifest.files.get(PLATFORM).cloned().ok_or_else(|| {
                UpdateError::new(UpdateErrorCode::Unsupported, "no download for this system")
            })?;
            size = file.size;
            release = Some(Release {
                version: manifest.version.clone(),
                file,
            });
        }
        *lock(&self.release) = release;
        Ok(UpdateCheck {
            current,
            latest: manifest.version,
            available,
            size,
        })
    }

    /// Downloads, checks and unpacks the release found by [`UpdateManager::check`].
    /// The running app is not touched yet.
    pub fn download(&self, on_progress: impl FnMut(UpdateProgress)) -> UpdateResult<()> {
        let _guard = self.start_working()?;
        self.cancelled.store(false, Ordering::SeqCst);
        *lock(&self.ready_version) = None;
        let (version, file) = lock(&self.release)
            .as_ref()
            .map(|r| (r.version.clone(), r.file.clone()))
            .ok_or_else(|| UpdateError::new(UpdateErrorCode::Failed, "check for updates first"))?;

        let target = install_target()?;
        let work = target.work_dir()?;
        prepare_work_dir(&work, &target)?;

        let result = (|| {
            let archive = work.join(DOWNLOAD_FILE);
            let url = format!("{}/{}", version_url(&version), file.name);
            download_file(&url, &file, &archive, &self.cancelled, on_progress)?;
            let binary = target.unpack(&archive, &work)?;
            let _ = fs::remove_file(&archive);
            probe_new_binary(&binary, &version)?;
            if self.cancelled.load(Ordering::SeqCst) {
                return Err(UpdateError::new(UpdateErrorCode::Cancelled, "cancelled"));
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                *lock(&self.ready_version) = Some(version);
                Ok(())
            }
            Err(err) => {
                let _ = fs::remove_dir_all(&work);
                Err(err)
            }
        }
    }

    /// Puts the downloaded version in place of the running one. The caller restarts the app.
    pub fn install(&self) -> UpdateResult<()> {
        let _guard = self.start_working()?;
        let version = lock(&self.ready_version)
            .take()
            .ok_or_else(|| UpdateError::new(UpdateErrorCode::Failed, "nothing to install"))?;
        let target = install_target()?;
        let work = target.work_dir()?;
        target.swap(&work)?;
        // Only drives the "updated" message, so a failure here must not undo a good update.
        let _ = fs::write(work.join(DONE_FILE), version);
        Ok(())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Called once the new version has opened its window. Removes the old version and returns the new
/// version number when an update has just been installed.
pub fn finish_update() -> Option<String> {
    let work = install_target().ok()?.work_dir().ok()?;
    finish_update_in(&work, env!("CARGO_PKG_VERSION"))
}

fn finish_update_in(work: &Path, current: &str) -> Option<String> {
    let version = fs::read_to_string(work.join(DONE_FILE)).ok()?;
    if version != current {
        return None;
    }
    let work = work.to_path_buf();
    std::thread::spawn(move || {
        // Windows keeps the old file locked until the old process is completely gone.
        for _ in 0..20 {
            if fs::remove_dir_all(&work).is_ok() || !work.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    Some(version)
}

pub fn release_page_url(version: Option<&str>) -> String {
    match version.and_then(|v| semver::Version::parse(v).ok()) {
        Some(v) => format!("{REPO_URL}/releases/tag/v{v}"),
        None => format!("{REPO_URL}/releases/latest"),
    }
}

// --- Release manifest -------------------------------------------------------------------------

/// Debug builds can point at a test server and key. Release builds ignore these variables.
fn debug_override(name: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(name).ok()
    } else {
        None
    }
}

fn latest_url() -> String {
    debug_override("RUSTPIX_UPDATE_URL")
        .unwrap_or_else(|| format!("{REPO_URL}/releases/latest/download"))
}

fn version_url(version: &str) -> String {
    debug_override("RUSTPIX_UPDATE_URL")
        .unwrap_or_else(|| format!("{REPO_URL}/releases/download/v{version}"))
}

fn public_key_pem() -> String {
    debug_override("RUSTPIX_UPDATE_KEY").unwrap_or_else(|| PUBLIC_KEY_PEM.to_string())
}

fn parse_public_key(pem: &str) -> Option<ed25519_compact::PublicKey> {
    // DER header of an Ed25519 public key; the 32 key bytes follow.
    const PREFIX: [u8; 12] = [
        0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
    ];
    let body: String = pem
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with("-----"))
        .collect();
    let der = base64::engine::general_purpose::STANDARD
        .decode(body)
        .ok()?;
    ed25519_compact::PublicKey::from_slice(der.strip_prefix(&PREFIX)?).ok()
}

fn read_manifest(json: &[u8], signature: &[u8], key_pem: &str) -> UpdateResult<Manifest> {
    let bad = |what: &str| UpdateError::new(UpdateErrorCode::BadFile, what);
    let key = parse_public_key(key_pem).ok_or_else(|| {
        UpdateError::new(
            UpdateErrorCode::Unsupported,
            "this build has no valid update key",
        )
    })?;
    let signature = std::str::from_utf8(signature)
        .ok()
        .and_then(|s| {
            base64::engine::general_purpose::STANDARD
                .decode(s.trim())
                .ok()
        })
        .and_then(|raw| ed25519_compact::Signature::from_slice(&raw).ok())
        .ok_or_else(|| bad("unreadable signature"))?;
    key.verify(json, &signature)
        .map_err(|_| bad("wrong signature on update.json"))?;

    let manifest: Manifest =
        serde_json::from_slice(json).map_err(|e| bad(&format!("unreadable update.json: {e}")))?;
    semver::Version::parse(&manifest.version).map_err(|_| bad("bad version in update.json"))?;
    for file in manifest.files.values() {
        let name_ok = !file.name.is_empty()
            && file
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
        if !name_ok || file.size == 0 || file.size > MAX_DOWNLOAD_BYTES || file.sha256.len() != 64 {
            return Err(bad("bad file entry in update.json"));
        }
    }
    Ok(manifest)
}

fn is_newer(latest: &str, current: &str) -> UpdateResult<bool> {
    let parse = |v: &str| {
        semver::Version::parse(v).map_err(|e| UpdateError::new(UpdateErrorCode::Failed, e))
    };
    Ok(parse(latest)? > parse(current)?)
}

// --- Download ---------------------------------------------------------------------------------

fn http_agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(STALL_TIMEOUT))
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .new_agent()
}

fn http_error(err: ureq::Error) -> UpdateError {
    let code = match err {
        ureq::Error::StatusCode(404) => UpdateErrorCode::NotPublished,
        _ => UpdateErrorCode::Offline,
    };
    UpdateError::new(code, err)
}

fn fetch_small(url: &str) -> UpdateResult<Vec<u8>> {
    let mut response = http_agent().get(url).call().map_err(http_error)?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_MANIFEST_BYTES)
        .read_to_vec()
        .map_err(http_error)
}

/// Reads on a separate thread, so Cancel works even when the connection hangs.
fn download_file(
    url: &str,
    expected: &ManifestFile,
    dest: &Path,
    cancelled: &AtomicBool,
    mut on_progress: impl FnMut(UpdateProgress),
) -> UpdateResult<()> {
    let (tx, rx) = sync_channel::<UpdateResult<Vec<u8>>>(16);
    let url = url.to_string();
    std::thread::spawn(move || {
        let mut reader = match http_agent().get(&url).call() {
            Ok(response) => response.into_body().into_reader(),
            Err(e) => {
                let _ = tx.send(Err(http_error(e)));
                return;
            }
        };
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let message = match reader.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => Ok(buf[..n].to_vec()),
                Err(e) => Err(UpdateError::new(UpdateErrorCode::Offline, e)),
            };
            let stop = message.is_err();
            if tx.send(message).is_err() || stop {
                return;
            }
        }
    });

    let mut out = File::create(dest).map_err(failed("create download file"))?;
    let mut hasher = Sha256::new();
    let total = expected.size;
    let mut downloaded = 0u64;
    let mut last_data = Instant::now();
    let mut last_report = Instant::now();
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Err(UpdateError::new(UpdateErrorCode::Cancelled, "cancelled"));
        }
        let chunk = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(message) => message?,
            Err(RecvTimeoutError::Timeout) if last_data.elapsed() < STALL_TIMEOUT => continue,
            Err(RecvTimeoutError::Timeout) => {
                return Err(UpdateError::new(
                    UpdateErrorCode::Offline,
                    "download stalled",
                ));
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        last_data = Instant::now();
        downloaded += chunk.len() as u64;
        if downloaded > total {
            return Err(UpdateError::new(
                UpdateErrorCode::BadFile,
                "download is larger than expected",
            ));
        }
        hasher.update(&chunk);
        out.write_all(&chunk).map_err(failed("save download"))?;
        if last_report.elapsed() >= Duration::from_millis(150) {
            last_report = Instant::now();
            on_progress(UpdateProgress { downloaded, total });
        }
    }
    out.sync_all().map_err(failed("save download"))?;

    if downloaded < total {
        return Err(UpdateError::new(
            UpdateErrorCode::Offline,
            format!("download stopped at {downloaded} of {total} bytes"),
        ));
    }
    let mut digest = String::with_capacity(64);
    for byte in hasher.finalize() {
        let _ = write!(digest, "{byte:02x}");
    }
    if !digest.eq_ignore_ascii_case(&expected.sha256) {
        return Err(UpdateError::new(
            UpdateErrorCode::BadFile,
            "SHA-256 does not match",
        ));
    }
    on_progress(UpdateProgress { downloaded, total });
    Ok(())
}

// --- Swapping files ---------------------------------------------------------------------------

/// What an update replaces: `RustPix.exe` in its folder, or the whole `RustPix.app`.
struct InstallTarget {
    path: PathBuf,
}

fn install_target() -> UpdateResult<InstallTarget> {
    let exe = std::env::current_exe().map_err(failed("find the app"))?;
    install_target_for(&exe)
}

#[cfg(not(target_os = "macos"))]
fn install_target_for(exe: &Path) -> UpdateResult<InstallTarget> {
    Ok(InstallTarget {
        path: exe.to_path_buf(),
    })
}

#[cfg(target_os = "macos")]
fn install_target_for(exe: &Path) -> UpdateResult<InstallTarget> {
    // macOS runs a quarantined app from a random read-only copy until the user moves it.
    if exe
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return Err(UpdateError::new(
            UpdateErrorCode::MoveApp,
            "macOS runs this app from a temporary copy",
        ));
    }
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(|p| InstallTarget {
            path: p.to_path_buf(),
        })
        .ok_or_else(|| UpdateError::new(UpdateErrorCode::Unsupported, "not inside an app bundle"))
}

fn prepare_work_dir(work: &Path, target: &InstallTarget) -> UpdateResult<()> {
    let denied = |e: std::io::Error| {
        let on_disk_image = cfg!(target_os = "macos") && target.path.starts_with("/Volumes");
        let code = if on_disk_image {
            UpdateErrorCode::MoveApp
        } else {
            UpdateErrorCode::NotWritable
        };
        UpdateError::new(code, format!("{}: {e}", work.display()))
    };
    if work.exists() {
        fs::remove_dir_all(work).map_err(denied)?;
    }
    fs::create_dir(work).map_err(denied)
}

impl InstallTarget {
    fn work_dir(&self) -> UpdateResult<PathBuf> {
        self.path
            .parent()
            .map(|dir| dir.join(WORK_DIR))
            .ok_or_else(|| UpdateError::new(UpdateErrorCode::Failed, "app has no parent folder"))
    }

    /// Moves the current version into the work folder and the new one into its place.
    /// A running program cannot be deleted on Windows, but it can be moved.
    fn swap_path(&self, new: &Path, old: &Path) -> UpdateResult<()> {
        fs::rename(&self.path, old)
            .map_err(|e| UpdateError::new(UpdateErrorCode::NotWritable, e))?;
        if let Err(err) = fs::rename(new, &self.path) {
            let detail = match fs::rename(old, &self.path) {
                Ok(()) => format!("put new version in place: {err}"),
                Err(undo) => format!("put new version in place: {err}; restore: {undo}"),
            };
            return Err(UpdateError::new(UpdateErrorCode::Failed, detail));
        }
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
impl InstallTarget {
    /// Takes only known file names out of the ZIP and returns the new program.
    fn unpack(&self, archive: &Path, work: &Path) -> UpdateResult<PathBuf> {
        let bad = |e: zip::result::ZipError| UpdateError::new(UpdateErrorCode::BadFile, e);
        let file = File::open(archive).map_err(failed("open download"))?;
        let mut zip = zip::ZipArchive::new(file).map_err(bad)?;
        for name in std::iter::once(PORTABLE_EXE).chain(PORTABLE_DOCS) {
            let mut entry = match zip.by_name(name) {
                Ok(entry) => entry,
                Err(zip::result::ZipError::FileNotFound) if name != PORTABLE_EXE => continue,
                Err(e) => return Err(bad(e)),
            };
            let mut out = File::create(work.join(name)).map_err(failed("unpack update"))?;
            std::io::copy(&mut entry, &mut out).map_err(failed("unpack update"))?;
            out.sync_all().map_err(failed("unpack update"))?;
        }
        let exe = work.join(PORTABLE_EXE);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o755))
                .map_err(failed("unpack update"))?;
        }
        Ok(exe)
    }

    fn swap(&self, work: &Path) -> UpdateResult<()> {
        self.swap_path(&work.join(PORTABLE_EXE), &work.join("old"))?;
        // The app already runs without these, so an open text file must not stop the update.
        if let Some(dir) = self.path.parent() {
            for name in PORTABLE_DOCS {
                let new = work.join(name);
                if new.exists() {
                    let _ = crate::config::atomic_replace_file(&new, &dir.join(name));
                }
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
impl InstallTarget {
    /// Copies `RustPix.app` out of the DMG and returns the program inside it.
    fn unpack(&self, archive: &Path, work: &Path) -> UpdateResult<PathBuf> {
        let mount = work.join("dmg");
        let bundle = work.join("RustPix.app");
        run_tool(
            Command::new("/usr/bin/hdiutil")
                .args(["attach", "-nobrowse", "-readonly", "-noautoopen"])
                .arg("-mountpoint")
                .arg(&mount)
                .arg(archive),
        )?;
        let copied = run_tool(
            Command::new("/usr/bin/ditto")
                .arg(mount.join("RustPix.app"))
                .arg(&bundle),
        );
        // Must be detached before anything deletes the work folder.
        let detached = run_tool(
            Command::new("/usr/bin/hdiutil")
                .args(["detach", "-force"])
                .arg(&mount),
        );
        copied?;
        detached?;
        run_tool(
            Command::new("/usr/bin/codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(&bundle),
        )?;
        Ok(bundle.join("Contents/MacOS/rustpix"))
    }

    fn swap(&self, work: &Path) -> UpdateResult<()> {
        self.swap_path(&work.join("RustPix.app"), &work.join("old.app"))
    }
}

#[cfg(target_os = "macos")]
fn run_tool(command: &mut Command) -> UpdateResult<()> {
    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(failed("run system tool"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(UpdateError::new(
        UpdateErrorCode::Failed,
        format!(
            "{:?}: {}",
            command.get_program(),
            String::from_utf8_lossy(&output.stderr).trim()
        ),
    ))
}

/// Starts the new program with `--version` before trusting it. Catches a file that this computer
/// cannot run or that security software blocks, while the current version is still in place.
fn probe_new_binary(binary: &Path, version: &str) -> UpdateResult<()> {
    let blocked = |detail: String| {
        UpdateError::new(UpdateErrorCode::Failed, format!("new version: {detail}"))
    };
    let mut command = Command::new(binary);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|e| blocked(e.to_string()))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < PROBE_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(blocked("did not answer".into()));
            }
            Err(e) => return Err(blocked(e.to_string())),
        }
    };
    let mut answer = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut answer);
    }
    if !status.success() {
        return Err(blocked(format!("stopped with {status}")));
    }
    // A windowed Windows program may print nothing here, so only a wrong answer counts.
    let answer = answer.trim();
    if !answer.is_empty() && answer.split_whitespace().last() != Some(version) {
        return Err(blocked(format!("answered {answer:?}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
