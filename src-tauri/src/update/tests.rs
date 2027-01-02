use super::*;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rustpix-update-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn test_key() -> (ed25519_compact::KeyPair, String) {
    let pair = ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new([7u8; 32]));
    let mut der = vec![
        0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
    ];
    der.extend_from_slice(pair.pk.as_ref());
    let body = base64::engine::general_purpose::STANDARD.encode(der);
    let pem = format!("-----BEGIN PUBLIC KEY-----\n{body}\n-----END PUBLIC KEY-----\n");
    (pair, pem)
}

fn sign(pair: &ed25519_compact::KeyPair, json: &str) -> Vec<u8> {
    let signature = pair.sk.sign(json.as_bytes(), None);
    let mut text = base64::engine::general_purpose::STANDARD.encode(signature.as_ref());
    text.push('\n');
    text.into_bytes()
}

fn manifest_json(name: &str) -> String {
    format!(
        r#"{{"version":"9.1.0","files":{{"windows-x64":{{"name":"{name}","size":10,"sha256":"{}"}}}}}}"#,
        "a".repeat(64)
    )
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn accepts_only_a_manifest_signed_with_our_key() {
    let (pair, pem) = test_key();
    let json = manifest_json("RustPix.zip");
    let signature = sign(&pair, &json);
    let manifest = read_manifest(json.as_bytes(), &signature, &pem).unwrap();
    assert_eq!(manifest.version, "9.1.0");
    assert_eq!(manifest.files["windows-x64"].size, 10);

    let changed = json.replace("9.1.0", "9.1.1");
    let err = read_manifest(changed.as_bytes(), &signature, &pem).unwrap_err();
    assert_eq!(err.code, UpdateErrorCode::BadFile);

    let other = ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new([8u8; 32]));
    let err = read_manifest(json.as_bytes(), &sign(&other, &json), &pem).unwrap_err();
    assert_eq!(err.code, UpdateErrorCode::BadFile);

    let err = read_manifest(json.as_bytes(), b"nonsense", &pem).unwrap_err();
    assert_eq!(err.code, UpdateErrorCode::BadFile);
}

#[test]
fn the_built_in_key_is_valid() {
    assert!(parse_public_key(PUBLIC_KEY_PEM).is_some());
}

#[test]
fn a_build_without_a_key_never_updates() {
    let (pair, _) = test_key();
    let json = manifest_json("RustPix.zip");
    let err = read_manifest(json.as_bytes(), &sign(&pair, &json), "").unwrap_err();
    assert_eq!(err.code, UpdateErrorCode::Unsupported);
}

#[test]
fn rejects_file_names_that_leave_the_release() {
    let (pair, pem) = test_key();
    for name in ["../evil.zip", "a/b.zip", "", "a.zip?x=1"] {
        let json = manifest_json(name);
        assert!(
            read_manifest(json.as_bytes(), &sign(&pair, &json), &pem).is_err(),
            "{name}"
        );
    }
}

#[test]
fn only_a_higher_version_is_an_update() {
    assert!(is_newer("0.10.0", "0.9.9").unwrap());
    assert!(!is_newer("0.3.0", "0.3.0").unwrap());
    assert!(!is_newer("0.2.9", "0.3.0").unwrap());
    assert!(!is_newer("0.4.0-beta.1", "0.4.0").unwrap());
}

/// Serves `body` once. `promised` is the Content-Length it claims. Keeps the connection open
/// for `hold` before closing it.
fn serve_once(body: Vec<u8>, promised: usize, hold: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/file", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap() > 2 {
            line.clear();
        }
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {promised}\r\n\r\n"
        );
        let _ = stream.write_all(&body);
        let _ = stream.flush();
        std::thread::sleep(hold);
    });
    url
}

fn download_error(served: Vec<u8>, promised: usize, expected: &[u8]) -> UpdateErrorCode {
    let dir = temp_dir(&format!("dl-{}-{promised}", served.len()));
    let file = ManifestFile {
        name: "f".into(),
        size: expected.len() as u64,
        sha256: sha256_hex(expected),
    };
    let url = serve_once(served, promised, Duration::ZERO);
    let err = download_file(&url, &file, &dir.join("f"), &AtomicBool::new(false), |_| {})
        .expect_err("must fail");
    let _ = fs::remove_dir_all(dir);
    err.code
}

#[test]
fn download_checks_size_and_hash() {
    let good = vec![5u8; 200_000];
    let dir = temp_dir("dl-ok");
    let file = ManifestFile {
        name: "f".into(),
        size: good.len() as u64,
        sha256: sha256_hex(&good),
    };
    let url = serve_once(good.clone(), good.len(), Duration::ZERO);
    let mut last = 0;
    let dest = dir.join("f");
    download_file(&url, &file, &dest, &AtomicBool::new(false), |p| {
        last = p.downloaded;
    })
    .unwrap();
    assert_eq!(last, good.len() as u64);
    assert_eq!(fs::read(&dest).unwrap(), good);
    let _ = fs::remove_dir_all(dir);

    let mut one_byte_off = good.clone();
    one_byte_off[1234] ^= 1;
    assert_eq!(
        download_error(one_byte_off, good.len(), &good),
        UpdateErrorCode::BadFile
    );
    let longer = vec![5u8; 200_001];
    assert_eq!(
        download_error(longer, 200_001, &good),
        UpdateErrorCode::BadFile
    );
    // The connection drops halfway.
    assert_eq!(
        download_error(good[..90_000].to_vec(), good.len(), &good),
        UpdateErrorCode::Offline
    );
}

#[test]
fn cancel_works_while_the_connection_hangs() {
    let dir = temp_dir("cancel");
    let file = ManifestFile {
        name: "f".into(),
        size: 1000,
        sha256: "a".repeat(64),
    };
    let url = serve_once(vec![1u8; 10], 1000, Duration::from_secs(8));
    let cancelled = std::sync::Arc::new(AtomicBool::new(false));
    let flag = cancelled.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, Ordering::SeqCst);
    });
    let started = Instant::now();
    let err = download_file(&url, &file, &dir.join("f"), &cancelled, |_| {}).unwrap_err();
    assert_eq!(err.code, UpdateErrorCode::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(4));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn old_version_comes_back_when_the_new_one_cannot_be_placed() {
    let dir = temp_dir("rollback");
    let app = dir.join("app");
    fs::write(&app, "old").unwrap();
    let target = InstallTarget { path: app.clone() };
    let err = target
        .swap_path(&dir.join("missing"), &dir.join("moved"))
        .unwrap_err();
    assert_eq!(err.code, UpdateErrorCode::Failed);
    assert_eq!(fs::read_to_string(&app).unwrap(), "old");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cleans_up_only_after_the_new_version_runs() {
    let dir = temp_dir("finish");
    let work = dir.join(WORK_DIR);
    fs::create_dir(&work).unwrap();
    assert_eq!(finish_update_in(&work, "2.0.0"), None);
    fs::write(work.join(DONE_FILE), "2.0.0").unwrap();
    assert_eq!(finish_update_in(&work, "1.0.0"), None);
    assert!(work.exists());

    assert_eq!(finish_update_in(&work, "2.0.0").as_deref(), Some("2.0.0"));
    let started = Instant::now();
    while work.exists() && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!work.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn release_page_link_is_always_ours() {
    assert!(release_page_url(Some("1.2.3")).ends_with("/releases/tag/v1.2.3"));
    assert!(release_page_url(Some("1.2.3/../../x")).ends_with("/releases/latest"));
    assert!(release_page_url(None).starts_with("https://github.com/chuotbeo8x/RustPix/"));
}

/// Not a test: `portable_update_replaces_a_running_app` runs a copy of this test program with
/// this name, to have an app that is running while it is replaced.
#[cfg(not(target_os = "macos"))]
#[test]
#[ignore = "helper process"]
fn helper_stays_open() {
    std::thread::sleep(Duration::from_secs(30));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn portable_update_replaces_a_running_app_and_keeps_user_files() {
    let dir = temp_dir("portable");
    // The user may have renamed the program.
    let app = dir.join(if cfg!(windows) {
        "My Pix.exe"
    } else {
        "My Pix"
    });
    fs::copy(std::env::current_exe().unwrap(), &app).unwrap();
    let mut running = Command::new(&app)
        .args(["--ignored", "--exact", "update::tests::helper_stays_open"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    fs::write(dir.join("config.json"), "my settings").unwrap();
    fs::write(dir.join("LICENSE"), "old license").unwrap();

    let zip_path = dir.join("update.zip");
    let mut zip = zip::ZipWriter::new(File::create(&zip_path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for (name, text) in [
        (PORTABLE_EXE, "new program"),
        ("LICENSE", "new license"),
        ("config.json", "default settings"),
        ("../escaped.txt", "x"),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();

    let target = install_target_for(&app).unwrap();
    let work = target.work_dir().unwrap();
    prepare_work_dir(&work, &target).unwrap();
    target.unpack(&zip_path, &work).unwrap();
    assert!(!work.join("config.json").exists());
    target.swap(&work).unwrap();

    assert!(running.try_wait().unwrap().is_none(), "app kept running");
    assert_eq!(fs::read_to_string(&app).unwrap(), "new program");
    assert_eq!(
        fs::read_to_string(dir.join("LICENSE")).unwrap(),
        "new license"
    );
    assert_eq!(
        fs::read_to_string(dir.join("config.json")).unwrap(),
        "my settings"
    );
    assert!(!dir.parent().unwrap().join("escaped.txt").exists());
    assert!(!dir.join("escaped.txt").exists());

    running.kill().unwrap();
    running.wait().unwrap();
    let _ = fs::remove_dir_all(dir);
}

#[cfg(target_os = "macos")]
#[test]
fn mac_update_replaces_the_whole_app() {
    let dir = temp_dir("mac");
    let make_app = |app: &Path, text: &str| {
        let macos = app.join("Contents/MacOS");
        fs::create_dir_all(&macos).unwrap();
        fs::copy("/bin/echo", macos.join("rustpix")).unwrap();
        fs::write(app.join("Contents/note.txt"), text).unwrap();
        fs::write(
            app.join("Contents/Info.plist"),
            r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>rustpix</string><key>CFBundleIdentifier</key><string>com.rustpix.test</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>"#,
        )
        .unwrap();
    };
    let source = dir.join("source");
    make_app(&source.join("RustPix.app"), "new");
    // note.txt directly in Contents is not a valid place for signed content.
    let resources = source.join("RustPix.app/Contents/Resources");
    fs::create_dir_all(&resources).unwrap();
    fs::rename(
        source.join("RustPix.app/Contents/note.txt"),
        resources.join("note.txt"),
    )
    .unwrap();
    run_tool(
        Command::new("/usr/bin/codesign")
            .args(["--force", "--deep", "--sign", "-"])
            .arg(source.join("RustPix.app")),
    )
    .unwrap();
    let dmg = dir.join("update.dmg");
    run_tool(
        Command::new("/usr/bin/hdiutil")
            .args(["create", "-fs", "HFS+", "-srcfolder"])
            .arg(&source)
            .arg(&dmg),
    )
    .unwrap();

    let installed = dir.join("My Pix.app");
    make_app(&installed, "old");
    let target = install_target_for(&installed.join("Contents/MacOS/rustpix")).unwrap();
    assert_eq!(target.path, installed);
    let work = target.work_dir().unwrap();
    prepare_work_dir(&work, &target).unwrap();
    let binary = target.unpack(&dmg, &work).unwrap();
    assert!(binary.is_file());
    target.swap(&work).unwrap();

    assert_eq!(
        fs::read_to_string(installed.join("Contents/Resources/note.txt")).unwrap(),
        "new"
    );
    assert!(work.join("old.app/Contents/note.txt").exists());
    let _ = fs::remove_dir_all(dir);
}

#[cfg(target_os = "macos")]
#[test]
fn mac_app_running_from_a_temporary_copy_is_told_to_move() {
    let exe = Path::new(
        "/private/var/folders/x/AppTranslocation/ABC/d/RustPix.app/Contents/MacOS/rustpix",
    );
    let err = install_target_for(exe).err().unwrap();
    assert_eq!(err.code, UpdateErrorCode::MoveApp);
}
