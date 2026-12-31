# Contributing to RustPix

Thank you for your interest in contributing to **RustPix**! Please follow the [Code of Conduct](CODE_OF_CONDUCT.md). Issues and pull requests in English or Vietnamese are both fine.

Report security problems privately as described in [SECURITY.md](SECURITY.md), not in a public issue.

## License & Contributor Terms

RustPix is licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)**.
By submitting a Pull Request or contribution to this repository, you agree that your contribution will be licensed under `AGPL-3.0-or-later`.

## Development Setup

1. Install **Rust (stable)** via [rustup.rs](https://rustup.rs/) (`rustfmt` and `clippy` components included).
2. On Windows, install **Visual Studio Build Tools** (Desktop development with C++ & Windows 10/11 SDK) and optionally **NASM** (`choco install nasm`) for AVX2/SIMD codec builds (`--features nasm-simd`).
3. Clone and run all verification checks:
   ```powershell
   git clone https://github.com/chuotbeo8x/RustPix.git
   cd RustPix
   cargo fmt --manifest-path src-tauri/Cargo.toml --check
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
   cargo test --manifest-path src-tauri/Cargo.toml --locked
   cargo check --manifest-path src-tauri/Cargo.toml --locked --features nasm-simd
   ```
4. Validate frontend ES modules, EN/VI i18n key parity, CSP hygiene, and WCAG AA contrast (requires Node.js):
   ```powershell
   node scripts/check-frontend.mjs
   node scripts/test-doc-detect.mjs
   node scripts/test-ratio-groups.mjs
   ```
5. Build release binary and package Portable ZIP:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\scripts\package-portable.ps1
   ```
   On macOS, run `./scripts/package-macos.sh` to build the DMG.

## Design Constraints

- **100% Portable**: Runtime configuration and portable artifacts (`config.json`, `RustPix_Output/`, `rustpix_clipboard/`) live relative to `std::env::current_exe()`. On macOS they live in Application Support and Pictures, because the executable is inside the app bundle.
- **100% Offline Frontend**: Do not introduce external CDNs, remote fonts, inline `<script>` / `style=` attributes, or third-party scripts in `ui/`.
- **Safe User Flows**: Batch compression, folder watching, Favicon generation, and HTTP API activation must preserve explicit user confirmation and non-destructive defaults.

## Pull Request Process

1. Fork the repository and create a branch from `main`.
2. Ensure `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --locked`, and `node scripts/check-frontend.mjs` all pass cleanly.
3. Open a Pull Request describing the motivation, changes, and verification performed. A maintainer reviews every external PR before it is merged into `main`.
4. For a change users will notice, add a line under **Unreleased** in [CHANGELOG.md](CHANGELOG.md).
5. When you add, remove or upgrade a direct dependency, commit `Cargo.lock` and update [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
