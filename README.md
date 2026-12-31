**English** | [Tiếng Việt](README.vi.md)

# RustPix — 100% Portable Image Optimizer

[![Latest release](https://img.shields.io/github/v/release/chuotbeo8x/RustPix)](https://github.com/chuotbeo8x/RustPix/releases/latest)
[![Build](https://github.com/chuotbeo8x/RustPix/actions/workflows/build-portable.yml/badge.svg?branch=main)](https://github.com/chuotbeo8x/RustPix/actions/workflows/build-portable.yml?query=branch%3Amain)
[![License: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue)](LICENSE)
[![Platforms: Windows and macOS](https://img.shields.io/badge/platform-Windows%20%7C%20macOS-lightgrey)](https://github.com/chuotbeo8x/RustPix/releases/latest)

A fast, multi-threaded desktop image compression and transformation tool built with **Rust + Tauri v2** and a **100% offline vanilla HTML/CSS/JS frontend** (zero external CDNs, bilingual **English / Vietnamese** UI, **System / Light / Dark** themes, responsive layout). Includes **System Tray**, **Watch Folder**, **CLI**, **Local HTTP API**, and true **100% Portable** packaging.

![RustPix main window](docs/images/screenshot-en.png)

## Download

**Windows**: get `RustPix-Portable-win-x64.zip` from the [latest release](https://github.com/chuotbeo8x/RustPix/releases/latest), unzip it and run `RustPix.exe`. No installer is needed.

**macOS 11 or later** (Apple silicon and Intel): releases after 0.2.0 include `RustPix-macOS-universal.dmg`. Open it and drag RustPix to Applications. On first launch macOS blocks the app: open **System Settings → Privacy & Security** and choose **Open Anyway**. Settings are kept in `~/Library/Application Support/com.rustpix.app`, and results go to `~/Pictures/RustPix_Output`.

**Updating**: open **Settings**, press **Check for updates**, then **Update**. Your settings stay. Version 0.3.0 and older need one manual download first: on Windows, extract the new ZIP over the old folder, but keep your own `config.json` if the ZIP contains one.

Releases are not code-signed, so Windows SmartScreen may show a warning on first launch. [SECURITY.md](SECURITY.md#verifying-a-download) shows how to check the download.

## Key Features

- **100% Portable & 100% Offline**: Stores settings in `config.json` right next to `RustPix.exe`. Zero remote CSS/JS/font requests. Supports **English / Tiếng Việt** and **System / Light / Dark** modes.
- **Separated Output Directory & Safe Defaults**:
  - **Dedicated Output Folder (default)**: Writes optimized files into `RustPix_Output/` (or your chosen directory), preserving source subfolder hierarchy while keeping original folders untouched and automatically excluded from scans.
  - **Sibling Folder Mode**: Creates a single `<folder>_optimized/` directory alongside a dropped folder (or `rustpix_output/` for loose files).
  - **Safe Atomic Overwrite**: Writes via temporary files and atomic rename when overwrite mode is explicitly confirmed.
- **Stage → Live RAM Sample Preview → Explicit Batch Confirmation**:
  - Dropping or picking files/folders stages items in a **Queued** list and computes an **in-memory sample preview** for instant **Before/After slider, Zoom/Pan, and Live Tuning** without writing to disk.
  - Every batch or automated write action (**Start Compression**, **Re-optimize All**, **Generate Favicon Bundle**, **Watch Folder**, **Local HTTP API**) asks for explicit confirmation showing item count, active settings, and exact destination.
  - **Clean 6-Tab Architecture & Standalone Tools**: Single-purpose views for **Optimize**, **Transform & Output**, **Tools** (standalone Favicon/PWA generator with custom manifest name/color/folder + quick **EXIF/GPS Inspector** independent of compression state), **Automation**, **Presets**, and **Settings**.
- **Crop documents**: finds an ID card, passport, license, bank card or page in a photo, corrects the perspective at full resolution, and saves JPG, PNG or PDF, one or many at a time. When the border is not certain, nothing is saved until you check the four corners. Runs on your computer with a bundled OpenCV build.
- **Clean SVG**: pick files or a folder, or paste code; removes leftovers, scripts, and web resources; checks that the picture is unchanged before saving; copies SVG, HTML, or React code.
- **Multi-Format & Visual Optimization**:
  - **JPEG** (`mozjpeg`), **PNG** (`imagequant` + `oxipng`), **WebP** (`libwebp`), **AVIF** (`ravif` pure-Rust encode + `rav1d`/`avif-parse` pure-Rust decode), **HEIC/HEIF** (`heif-oxide`), **Animated GIF** (`gif` delta frames), **SVG** (`quick-xml` XSS-hardened cleanup), **BMP/TIFF**.
  - Auto EXIF orientation rotation (`kamadak-exif`), ICC → **sRGB** color normalization (`lcms2`), optional artist/copyright preservation, **Photo vs. Graphic** classification, **DSSIM** binary search (`dssim-core`), **Max Target KB** solver, **Auto-Trim**, aspect-ratio **Crop**, responsive **`srcset`** export, **Favicon/PWA** generator, and text/logo **Watermarks**.
- **AI Studio (optional)**: Background removal (U2Netp) and 2x/4x upscaling (Real-ESRGAN) that run on your CPU. Each model (about 5 MB) is downloaded only when you press Download, then works offline.
- **Decoupled Workflow Automation**: **Clipboard (`Ctrl+V`)** instant compress & copy-back, **Watch Folder** daemon (`notify`) with independent pinned Preset & output folder, Bearer-authenticated loopback **Local HTTP API** (`tiny_http` with pinned `default_preset_id`, explicit disable query params like `watermark=0` / `auto_trim=0` / `crop=none` / `dssim=0` / `target_kb=0`, and `/optimize-paths` opt-in), **System Tray**, **Single-Instance** CLI forwarding, **Windows Explorer Context Menu (HKCU)**, and deterministic **CLI** (`clap` with `--clean` & `--no-*` overrides). Process-wide path locking serializes concurrent file writes across channels.

## Building & Packaging from Source

Requires **Rust**, **Visual Studio C++ Build Tools**, and **Windows SDK** on Windows (install **NASM** optionally for `--features nasm-simd` AVX2/SIMD codecs):

```powershell
# Run Rust unit tests, lints & frontend checks
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
node scripts/check-frontend.mjs
node scripts/test-doc-detect.mjs

# Run desktop app in development mode
cargo tauri dev

# Build release binary and package 100% Portable ZIP + SHA256SUMS.txt (auto-enables nasm-simd if NASM is installed)
powershell -ExecutionPolicy Bypass -File .\scripts\package-portable.ps1
```

### macOS

Requires **Rust**, **Xcode Command Line Tools** and **Node.js**. This builds one app for both Apple silicon and Intel:

```bash
./scripts/package-macos.sh
```

Official releases are built automatically from clean repository sources on GitHub-hosted `windows-latest` and `macos-latest` runners via [.github/workflows/build-portable.yml](.github/workflows/build-portable.yml). See [SECURITY.md](SECURITY.md#verifying-a-download) to check a download against the published checksums.

## Project Structure

```text
RustPix/
├── LICENSE                     # GNU AGPL-3.0-or-later
├── README.md                   # Main documentation (English)
├── README.vi.md                # Vietnamese documentation
├── PRIVACY.md                  # What the app stores and when it uses the network
├── CHANGELOG.md                # Changes in each release
├── CODE_OF_CONDUCT.md          # Contributor Covenant 2.1
├── THIRD_PARTY_LICENSES.md     # Rust dependency license inventory
├── SECURITY.md                 # Download verification, security controls & reporting
├── CONTRIBUTING.md             # Contributor guide & AGPL-3.0-or-later terms
├── .github/workflows/
│   └── build-portable.yml      # GitHub Actions CI: fmt, clippy, frontend check, test, Windows ZIP & macOS DMG
├── scripts/
│   ├── generate-notices.mjs    # Collects the license text of every bundled library
│   ├── check-frontend.mjs      # Offline validator: JS syntax, CSP hygiene, EN/VI i18n parity & WCAG AA contrast
│   ├── test-doc-detect.mjs     # Checks the document finder on drawn scenes
│   ├── build-opencv-js.sh      # Rebuilds the small OpenCV file in ui/vendor
│   ├── package-macos.sh        # macOS packager (universal app + licenses + DMG)
│   ├── smoke-test-macos.sh     # Opens the app from the DMG and checks it works
│   └── package-portable.ps1    # Portable packager (.exe + licenses + SHA256SUMS)
├── ui/                         # 100% offline vanilla HTML/CSS/JS ES-module frontend (WCAG AA + strict CSP)
│   ├── logo.png                # Application icon
│   ├── theme-init.js           # Early light/dark theme bootstrap
│   ├── i18n.js                 # Offline EN / VI localization dictionary & DOM translator
│   ├── ui-kit.js               # Accessible portal Select, Focus Trap, Alert/Confirm Dialog & Toast primitives
│   ├── styles.css              # Light/Dark semantic design system & mobile-responsive layout
│   ├── index.html
│   ├── vendor/                 # Bundled OpenCV build used to find documents
│   └── js/                     # Modular vanilla ES modules (state, theme-lang, results-table, compare, exif, tools, presets, automation, watermark, main)
└── src-tauri/
    ├── Cargo.toml              # Size-optimized release profile (opt-level="z" + codec opt-level=3) & optional nasm-simd feature
    ├── build.rs
    ├── tauri.conf.json         # Tauri v2 configuration (strict offline CSP, minWidth: 640)
    ├── capabilities/
    │   └── default.json        # Tauri permissions
    ├── icons/                  # App icon assets (PNG, ICO, ICNS)
    └── src/
        ├── main.rs             # Dual-mode entrypoint (GUI / CLI)
        ├── lib.rs              # Tauri builder, single-instance forwarding, dynamic tray, WatchManager & ApiManager
        ├── config.rs           # Portable atomic config.json, channel-independent resolution, CSPRNG token & OutputMode
        ├── avif_dec.rs         # Bounded pure-Rust AVIF decoder (rav1d + avif-parse + yuv)
        ├── color.rs            # Bounded multi-format decoder (incl. AVIF/HEIC/HEIF) & ICC -> sRGB (lcms2)
        ├── visual.rs           # Photo/Graphic classifier & DSSIM binary search (dssim-core)
        ├── watermark.rs        # Cached logo & text (ab_glyph) watermarking
        ├── gif_opt.rs          # Bounded animated GIF optimizer (disposal clearance, trim, crop)
        ├── doc_crop.rs         # Crop documents tool: perspective, look, JPG/PNG/PDF
        ├── svg_clean.rs        # Clean SVG tool: 3 levels, text color, viewBox (svgm-core)
        ├── svg_opt.rs          # XSS-hardened SVG sanitizer & minifier (quick-xml)
        ├── favicon.rs          # Favicon & PWA icon bundle generator
        ├── shell_ext.rs        # Windows Explorer HKCU context menu integration
        ├── processor/          # Modular pipeline (paths + write locks, transforms, encoders, metadata, PreviewCache)
        ├── clipboard.rs        # Clipboard image read/write (arboard)
        ├── watcher.rs          # Bounded background folder watcher daemon (notify) with pinned preset/output
        ├── api.rs              # Authenticated loopback HTTP API server (tiny_http) with pinned preset & disable flags
        ├── cli.rs              # CLI mode (clap) incl. --clean, --no-*, --output-dir, --resize-mode, --allow-lan & default-config
        └── commands.rs         # Tauri commands, preview cache, cancellation guard & token management
```

## License & Privacy

- **License**: Copyright (C) 2026 chuotbeo8x and RustPix contributors. **RustPix** is free and open-source software licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)**. See [LICENSE](LICENSE) for the full text and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for the libraries it uses.
- **Privacy**: Images are processed **on your device** and never uploaded. There is no telemetry. RustPix goes online only when you check for updates or download an AI model; see [PRIVACY.md](PRIVACY.md).

## Contributing

Bug reports and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).
