# Third-Party Licenses

**RustPix** is distributed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)** (see [LICENSE](LICENSE)).

Compiled binaries statically link direct Rust crates listed in [src-tauri/Cargo.toml](src-tauri/Cargo.toml) along with their transitive dependencies. The tables below list the direct dependencies and the licenses they declare on crates.io.

The release ZIP also contains `THIRD_PARTY_NOTICES.txt` with every library in the binary and its full license text. The macOS app keeps the same file in `RustPix.app/Contents/Resources`. To create it yourself, run `node scripts/generate-notices.mjs THIRD_PARTY_NOTICES.txt`.

## Strong Copyleft Dependencies

| Crate | Version Spec | License | Notes |
| ----- | ------------ | ------- | ----- |
| `dssim-core` | `3` | `AGPL-3.0` | Perceptual structural similarity (DSSIM) |
| `imagequant` | `4` | `GPL-3.0-or-later` | Lossy PNG palette quantization |

## Weak Copyleft Dependencies

| Crate | Version Spec | License | Purpose |
| ----- | ------------ | ------- | ------- |
| `avif-parse` | `2` | `MPL-2.0` | ISOBMFF AVIF container & sequence header parser |

## Permissive & Public-Domain Dependencies

| Crate | Version Spec | License | Purpose |
| ----- | ------------ | ------- | ------- |
| `tauri` | `2` | `Apache-2.0 OR MIT` | Desktop application shell & tray |
| `tauri-build` | `2` | `Apache-2.0 OR MIT` | Tauri build script support |
| `tauri-plugin-dialog` | `2` | `Apache-2.0 OR MIT` | Native file & folder picker dialogs |
| `tauri-plugin-single-instance` | `2` | `Apache-2.0 OR MIT` | Single-instance CLI argument forwarding (desktop targets) |
| `serde` | `1` | `MIT OR Apache-2.0` | Serialization framework |
| `serde_json` | `1` | `MIT OR Apache-2.0` | JSON config & preset parsing |
| `rayon` | `1.10` | `MIT OR Apache-2.0` | Data-parallel batch processing |
| `walkdir` | `3.1` | `Unlicense OR MIT` | Recursive directory traversal |
| `image` | `0.25` | `MIT OR Apache-2.0` | Core image decoding & pixel buffers |
| `fast_image_resize` | `5` | `MIT OR Apache-2.0` | SIMD-accelerated Lanczos3 resizing |
| `mozjpeg` | `0.10` | `IJG` (with underlying BSD-3-Clause / Zlib C sources) | MozJPEG encoder (this software is based in part on the work of the Independent JPEG Group) |
| `png` | `0.17` | `MIT OR Apache-2.0` | PNG encoder/decoder |
| `oxipng` | `10` | `MIT` | Lossless PNG compression |
| `webp` | `0.3` | `MIT OR Apache-2.0` | libwebp encoder bindings |
| `kamadak-exif` | `0.6` | `BSD-2-Clause` | EXIF metadata & orientation parser |
| `lcms2` | `6` | `MIT` | LittleCMS2 ICC color profile transforms |
| `imgref` | `1` | `CC0-1.0 OR Apache-2.0` | Strided 2D pixel slice wrapper |
| `rgb` | `0.8` | `MIT` | Typed RGB/RGBA pixel structs |
| `ab_glyph` | `0.2` | `Apache-2.0` | Embedded font rasterization for watermarks |
| `base64` | `0.23` | `MIT OR Apache-2.0` | Base64 data URI encoding |
| `arboard` | `3` | `MIT OR Apache-2.0` | Cross-platform clipboard image read/write |
| `notify` | `6` | `CC0-1.0` | Filesystem event watcher |
| `gif` | `0.13` | `MIT OR Apache-2.0` | Animated GIF decoder & encoder |
| `quick-xml` | `0.42` | `MIT` | Streaming XML parser/writer for SVG cleanup |
| `svgm-core` | `0.4` | `MIT OR Apache-2.0` | SVG path and structure optimizer for the Clean SVG tool |
| `clap` | `4` | `MIT OR Apache-2.0` | CLI argument parser |
| `tiny_http` | `0.12` | `MIT OR Apache-2.0` | Embedded local loopback HTTP server |
| `ravif` | `0.11` | `BSD-3-Clause` | Pure-Rust AVIF encoder (`rav1e`) |
| `rav1d` | `1` | `BSD-2-Clause` | Pure-Rust AV1 video/image decoder |
| `yuv` | `0.8` | `BSD-3-Clause OR Apache-2.0` | SIMD-accelerated YUV/YCoCg-to-RGB color conversion for AVIF decode |
| `bytemuck` | `1` | `Zlib OR Apache-2.0 OR MIT` | Safe aligned pixel slice casting |
| `getrandom` | `0.2` | `MIT OR Apache-2.0` | OS CSPRNG entropy for Local HTTP API Bearer tokens |
| `heif-oxide` | `0.2` | `MIT OR Apache-2.0` | Pure-Rust HEIC/HEIF image decoder |

| `tract-onnx` | `0.23` | `MIT OR Apache-2.0` | Runs the optional AI models on the CPU |
| `ureq` | `3` | `MIT OR Apache-2.0` | Downloads AI models and app updates over HTTPS |
| `sha2` | `0.11` | `MIT OR Apache-2.0` | SHA-256 of downloaded AI models and app updates |
| `ed25519-compact` | `2` | `MIT` | Checks the signature of app updates |
| `semver` | `1` | `MIT OR Apache-2.0` | Compares version numbers |
| `zip` | `9` | `MIT` | Unpacks app updates (not in the macOS app) |

## Bundled Interface Libraries

| Library | Version | License | Purpose |
| ------- | ------- | ------- | ------- |
| OpenCV (`ui/vendor/opencv.js`) | `4.12.0` | `Apache-2.0` | Finds document borders in photos. A small build made by `scripts/build-opencv-js.sh`; full text in `ui/vendor/opencv-LICENSE.txt` |

## AI Models

These models are not part of the RustPix download. The app fetches one only when the user asks for it.

| Model | License stated in the app | Source |
| ----- | ------------------------- | ------ |
| U2Netp | `Apache-2.0` | [danielgatis/rembg](https://github.com/danielgatis/rembg) |
| Real-ESRGAN General x4v3 | `BSD-3-Clause` | [qualcomm/Real-ESRGAN-General-x4v3](https://huggingface.co/qualcomm/Real-ESRGAN-General-x4v3) |

## Attribution Notices

- **Independent JPEG Group (MozJPEG)**: This software is based in part on the work of the Independent JPEG Group.
- **Pure-Rust AVIF Decoding (`rav1d` + `avif-parse` + `yuv`)**: AVIF decoding runs 100% locally in memory using pure-Rust `rav1d` and `avif-parse` without spawning external codecs or requiring `nasm` (optional `--features nasm-simd` adds x86/x64 SIMD speedups when NASM is available).
- **Text Watermark Fonts**: `src-tauri/src/watermark.rs` dynamically reads available OS system fonts (`Segoe UI`, `Arial`, `Calibri`, `Tahoma`, `DejaVu Sans`, `Liberation Sans`) at runtime and uses a built-in bitmap glyph fallback when no system font is present — no third-party font binary is bundled into the executable.
