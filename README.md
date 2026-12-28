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
  - **Clean 6-Tab Architecture & Standalone Tools**: Single-purpose views for **Optimize**, **Transform & Output**, **Tools** (standalone Favicon/PWA generator with custom manifest name/color/folder + quick **EXIF/GPS Inspector** independent of compression state), **Automation**, **Presets**, and **Settings**.
- **Clean SVG**: pick files or a folder, or paste code; removes leftovers, scripts, and web resources; checks that the picture is unchanged before saving; copies SVG, HTML, or React code.
- **Multi-Format & Visual Optimization**:
  - **JPEG** (`mozjpeg`), **PNG** (`imagequant` + `oxipng`), **WebP** (`libwebp`), **AVIF** (`ravif` pure-Rust encode + `rav1d`/`avif-parse` pure-Rust decode), **HEIC/HEIF** (`heif-oxide`), **Animated GIF** (`gif` delta frames), **SVG** (`quick-xml` XSS-hardened cleanup), **BMP/TIFF**.
  - Auto EXIF orientation rotation (`kamadak-exif`), ICC → **sRGB** color normalization (`lcms2`), optional artist/copyright preservation, **Photo vs. Graphic** classification, **DSSIM** binary search (`dssim-core`), **Max Target KB** solver, **Auto-Trim**, aspect-ratio **Crop**, responsive **`srcset`** export, **Favicon/PWA** generator, and text/logo **Watermarks**.
- **Decoupled Workflow Automation**: **Clipboard (`Ctrl+V`)** instant compress & copy-back, **Watch Folder** daemon (`notify`) with independent pinned Preset & output folder, Bearer-authenticated loopback **Local HTTP API** (`tiny_http` with pinned `default_preset_id`, explicit disable query params like `watermark=0` / `auto_trim=0` / `crop=none` / `dssim=0` / `target_kb=0`, and `/optimize-paths` opt-in), **System Tray**, **Single-Instance** CLI forwarding, **Windows Explorer Context Menu (HKCU)**, and deterministic **CLI** (`clap` with `--clean` & `--no-*` overrides). Process-wide path locking serializes concurrent file writes across channels.

## Building & Packaging from Source

Requires **Rust**, **Visual Studio C++ Build Tools**, and **Windows SDK** on Windows (install **NASM** optionally for `--features nasm-simd` AVX2/SIMD codecs):

```powershell
# Run Rust unit tests, lints & frontend checks
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
node scripts/check-frontend.mjs

# Run desktop app in development mode
cargo tauri dev

# Build release binary and package 100% Portable ZIP + SHA256SUMS.txt (auto-enables nasm-simd if NASM is installed)
powershell -ExecutionPolicy Bypass -File .\scripts\package-portable.ps1
```

### macOS

Requires **Rust**, **Xcode Command Line Tools** and **Node.js**. This builds one app for both Apple silicon and Intel (macOS 11 or later):

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npx @tauri-apps/cli@2 build --target universal-apple-darwin --bundles app,dmg
```

The macOS build is not signed with an Apple Developer ID. On first launch macOS blocks it: open **System Settings → Privacy & Security** and choose **Open Anyway**. Settings and AI models are stored in `~/Library/Application Support/com.rustpix.app`, and results go to `~/Pictures/RustPix_Output`.

Official releases are built automatically from clean repository sources on GitHub-hosted `windows-latest` and `macos-latest` runners via [.github/workflows/build-portable.yml](.github/workflows/build-portable.yml). See [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) for release build governance and [SECURITY.md](SECURITY.md) for signature and `SHA256SUMS.txt` verification instructions.

## Project Structure

```text
RustPix/
├── LICENSE                     # GNU AGPL-3.0-or-later
├── README.md                   # Main documentation (English)
├── README.vi.md                # Vietnamese documentation
├── CODE_SIGNING_POLICY.md      # SignPath Foundation code signing & privacy policy
├── THIRD_PARTY_LICENSES.md     # Rust dependency license inventory
├── SECURITY.md                 # Signature verification, security controls & reporting
├── CONTRIBUTING.md             # Contributor guide & AGPL-3.0-or-later terms
├── .github/workflows/
│   └── build-portable.yml      # GitHub Actions CI: fmt, clippy, frontend check, test & portable Windows build
├── scripts/
│   ├── check-frontend.mjs      # Offline validator: JS syntax, CSP hygiene, EN/VI i18n parity & WCAG AA contrast
│   └── package-portable.ps1    # Portable packager (.exe + config.json + LICENSE + SHA256SUMS)
├── ui/                         # 100% offline vanilla HTML/CSS/JS ES-module frontend (WCAG AA + strict CSP)
│   ├── logo.png                # Application icon
│   ├── theme-init.js           # Early light/dark theme bootstrap
│   ├── i18n.js                 # Offline EN / VI localization dictionary & DOM translator
│   ├── ui-kit.js               # Accessible portal Select, Focus Trap, Alert/Confirm Dialog & Toast primitives
│   ├── styles.css              # Light/Dark semantic design system & mobile-responsive layout
│   ├── index.html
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

## License, Privacy & Code Signing

- **License**: **RustPix** is free and open-source software licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)**. See [LICENSE](LICENSE) for the full license text and [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) for direct Rust crate attributions.
- **Privacy Policy**: RustPix processes all images **100% locally on your device**, includes zero telemetry or analytics, and never uploads images to any remote server. See [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md#4-privacy-policy) for details.
- **Code Signing Policy**: Free code signing provided by SignPath.io, certificate by SignPath Foundation. Applies to official signed binaries published via GitHub Releases; see [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) and [SECURITY.md](SECURITY.md) for signing governance and verification steps ([SignPath.io](https://signpath.io) / [SignPath Foundation](https://signpath.org)).
