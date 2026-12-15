**English** | [Tiếng Việt](README.vi.md)

# RustPix — 100% Portable Image Optimizer

A fast, multi-threaded desktop image compression and transformation tool built with **Rust + Tauri v2** and a **100% offline vanilla HTML/CSS/JS frontend** (zero external CDNs, bilingual **English / Vietnamese** UI, **System / Light / Dark** themes, responsive layout). Includes **System Tray**, **Watch Folder**, **CLI**, **Local HTTP API**, and true **100% Portable** packaging.

## Key Features

- **100% Portable & 100% Offline**: Stores settings in `config.json` right next to `RustPix.exe`. Zero remote CSS/JS/font requests. Supports **English / Tiếng Việt** and **System / Light / Dark** modes.
- **Separated Output Directory & Safe Defaults**:
  - **Dedicated Output Folder (default)**: Writes optimized files into `RustPix_Output/` (or your chosen directory), preserving source subfolder hierarchy while keeping original folders untouched and automatically excluded from scans.
  - **Sibling Folder Mode**: Creates a single `<folder>_optimized/` directory alongside a dropped folder (or `rustpix_output/` for loose files).
  - **Safe Atomic Overwrite**: Writes via temporary files and atomic rename when overwrite mode is explicitly confirmed.
- **Stage → Live RAM Sample Preview → Explicit Batch Confirmation**:
  - Dropping or picking files/folders stages items in a **Queued** list and computes an **in-memory sample preview** for instant **Before/After slider, Zoom/Pan, and Live Tuning** without writing to disk.
  - Every batch or automated write action (**Start Compression**, **Re-optimize All**, **Generate Favicon Bundle**, **Watch Folder**, **Local HTTP API**) asks for explicit confirmation showing item count, active settings, and exact destination.
- **Multi-Format & Visual Optimization**:
  - **JPEG** (`mozjpeg`), **PNG** (`imagequant` + `oxipng`), **WebP** (`libwebp`), **AVIF** (`ravif` pure-Rust), **HEIC/HEIF** (`heif-oxide`), **Animated GIF** (`gif` delta frames), **SVG** (`quick-xml` cleanup), **BMP/TIFF**.
  - Auto EXIF orientation rotation (`kamadak-exif`), ICC → **sRGB** color normalization (`lcms2`), optional artist/copyright preservation, **Photo vs. Graphic** classification, **DSSIM** binary search (`dssim-core`), **Max Target KB** solver, **Auto-Trim**, aspect-ratio **Crop**, responsive **`srcset`** export, **Favicon/PWA** generator, and text/logo **Watermarks**.
- **Workflow Automation**: **Clipboard (`Ctrl+V`)** instant compress & copy-back, **Watch Folder** daemon (`notify`), loopback **Local HTTP API** (`tiny_http`), **System Tray**, **Windows Explorer Context Menu (HKCU)**, and full **CLI** (`clap`).

## Building & Packaging from Source

Requires **Rust**, **Visual Studio C++ Build Tools**, and **Windows SDK** on Windows:

```powershell
# Run unit tests
cargo test --manifest-path src-tauri/Cargo.toml

# Run desktop app in development mode
cargo tauri dev

# Build release binary and package 100% Portable ZIP + SHA256SUMS.txt
powershell -ExecutionPolicy Bypass -File .\scripts\package-portable.ps1
```

Official releases are built automatically from clean repository sources on GitHub-hosted `windows-latest` runners via [.github/workflows/build-portable.yml](.github/workflows/build-portable.yml). See [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) for release build governance and [SECURITY.md](SECURITY.md) for signature and `SHA256SUMS.txt` verification instructions.

## Project Structure

```text
RustPix/
├── LICENSE                     # GNU AGPL-3.0-or-later
├── README.md                   # Main documentation (English)
├── README.vi.md                # Vietnamese documentation
├── CODE_SIGNING_POLICY.md      # SignPath Foundation code signing & privacy policy
├── THIRD_PARTY_LICENSES.md     # Rust dependency license inventory
├── SECURITY.md                 # Signature verification & vulnerability reporting
├── CONTRIBUTING.md             # Contributor guide & AGPL-3.0-or-later terms
├── .github/workflows/
│   └── build-portable.yml      # GitHub Actions CI: test & portable Windows build
├── scripts/
│   └── package-portable.ps1    # Portable packager (.exe + config.json + LICENSE + SHA256SUMS)
├── ui/                         # 100% offline vanilla HTML/CSS/JS frontend
│   ├── logo.png                # Application icon
│   ├── i18n.js                 # Offline EN / VI localization dictionary & DOM translator
│   ├── ui-kit.js               # Custom portal Select, Alert/Confirm Dialog & Toast primitives
│   ├── styles.css              # Light/Dark semantic design system & mobile-responsive layout
│   ├── index.html
│   └── app.js
└── src-tauri/
    ├── Cargo.toml              # Size-optimized release profile (opt-level="z", lto=true, strip=true)
    ├── build.rs
    ├── tauri.conf.json         # Tauri v2 configuration (withGlobalTauri: true)
    ├── capabilities/
    │   └── default.json        # Tauri permissions
    ├── icons/                  # App icon assets (PNG, ICO, ICNS)
    └── src/
        ├── main.rs             # Dual-mode entrypoint (GUI / CLI)
        ├── lib.rs              # Tauri builder, system tray, WatchManager & ApiManager
        ├── config.rs           # Portable config.json, LanguageMode & OutputMode
        ├── color.rs            # Multi-format decoder (incl. HEIC/HEIF) & ICC -> sRGB (lcms2)
        ├── visual.rs           # Photo/Graphic classifier & DSSIM binary search (dssim-core)
        ├── watermark.rs        # Text (ab_glyph) and logo image watermarking
        ├── gif_opt.rs          # Animated GIF optimizer
        ├── svg_opt.rs          # SVG sanitizer & minifier (quick-xml)
        ├── favicon.rs          # Favicon & PWA icon bundle generator
        ├── shell_ext.rs        # Windows Explorer HKCU context menu integration
        ├── processor.rs        # Read-only scanner, RAM preview & Rayon optimization pipeline
        ├── clipboard.rs        # Clipboard image read/write (arboard)
        ├── watcher.rs          # Background folder watcher daemon (notify)
        ├── api.rs              # Loopback HTTP API server (tiny_http)
        ├── cli.rs              # CLI mode (clap)
        └── commands.rs         # Tauri commands & cancellation state
```

## License, Privacy & Code Signing

- **License**: **RustPix** is free and open-source software licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)**. See [LICENSE](LICENSE) for the full license text and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for direct Rust crate attributions.
- **Privacy Policy**: RustPix processes all images **100% locally on your device**, includes zero telemetry or analytics, and never uploads images to any remote server. See [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md#4-privacy-policy) for details.
- **Code Signing Policy**: Free code signing provided by SignPath.io, certificate by SignPath Foundation. Applies to official signed binaries published via GitHub Releases; see [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) and [SECURITY.md](SECURITY.md) for signing governance and verification steps ([SignPath.io](https://signpath.io) / [SignPath Foundation](https://signpath.org)).
