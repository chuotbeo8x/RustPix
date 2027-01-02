# Security Policy

## Supported Versions

Security fixes are released for the latest minor version:

| Version | Supported |
| ------- | --------- |
| `0.3.x` | Yes       |
| `0.2.x` | No        |
| `0.1.x` | No        |

## Verifying a Download

RustPix releases are **not code-signed**, so Windows and macOS cannot show a verified publisher. Download only from [GitHub Releases](https://github.com/chuotbeo8x/RustPix/releases). GitHub Actions builds every release from a version tag using [build-portable.yml](.github/workflows/build-portable.yml).

Compare the SHA-256 of your files with `SHA256SUMS.txt` from the same release:

```powershell
Get-FileHash .\RustPix.exe, .\RustPix-Portable-win-x64.zip -Algorithm SHA256
```

On macOS, download `SHA256SUMS-macOS.txt` to the same folder as the DMG and run:

```bash
shasum -a 256 -c SHA256SUMS-macOS.txt
```

This detects a damaged or altered download. It is not a replacement for a signature, because the checksums are published in the same place as the files.

### Updates inside the app

Each release has an `update.json` file with the version and the SHA-256 of each download, signed with an Ed25519 key that belongs to this project. The app contains the public key ([update-key.pub](src-tauri/update-key.pub)). It installs a download only if the signature and the hash are right and the version is newer. The private key is a GitHub Actions secret, so this does not protect against someone who takes over the GitHub account.

## Security Controls

RustPix processes all images 100% locally and enforces defense-in-depth protections:

- **Offline WebView CSP**: Enforces `default-src 'self'` with no inline scripts (`theme-init.js` + native ES modules under `ui/js/`) and blocks remote asset or font fetches.
- **Local HTTP API Hardening**:
  - Binds to loopback (`127.0.0.1`) by default (`allow_lan` is CLI-only explicit opt-in).
  - Requires constant-time `Authorization: Bearer <api_token>` authentication on all non-`/health` endpoints with a 256-bit OS CSPRNG token auto-provisioned in `config.json`.
  - Validates loopback `Origin` and `Host` headers to prevent DNS rebinding / cross-site browser requests.
  - Disables `/optimize-paths` filesystem path processing by default (`http_api.allow_paths_endpoint = false`).
- **SVG & Decoder Safety**:
  - Strips `<script>`, `<foreignObject>`, `<iframe>`, `<object>`, `<embed>`, `<applet>`, `<handler>`, `<listener>`, `on*` event attributes, dangerous `javascript:` / `vbscript:` / `data:text/html` URIs, and unsafe CSS constructs (`expression(`, `@import`, `-moz-binding`, `behavior:`) even when copyright metadata is retained.
  - Bounds raster/HEIC/AVIF/GIF decoders against integer overflows and memory bombs (`image::Limits`, `heif_oxide::Limits`, `rav1d::Dav1dSettings::frame_size_limit`, `gif::MemoryLimit`).

## Reporting a Vulnerability

If you discover a security vulnerability (for example, in image decoding, SVG sanitization, path resolution, or the Local HTTP API):

- **Do not** open a public GitHub issue with exploit details.
- Report privately via GitHub **Security Advisories** (`Security` tab → *Report a vulnerability*) or email **`hoanggiap@gmail.com`**.
- Include steps to reproduce, affected version/commit, and sample input if applicable.

We aim to acknowledge reports within 72 hours and coordinate a fix and release advisory promptly.
