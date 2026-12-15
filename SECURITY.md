# Security Policy

## Supported Versions

Security fixes and signed releases are provided for the latest minor release on the `main` branch:

| Version | Supported |
| ------- | --------- |
| `0.1.x` | Yes       |

## Verifying Official Releases

1. Check Authenticode signature on `RustPix.exe` (for SignPath-signed releases):
   ```powershell
   Get-AuthenticodeSignature .\RustPix.exe | Format-List Status, SignerCertificate, TimeStamperCertificate
   ```
   Official signed binaries report `Status : Valid` with a certificate issued by **SignPath Foundation**.
2. Verify SHA-256 checksums against `SHA256SUMS.txt` attached to each GitHub Release:
   ```powershell
   Get-FileHash .\RustPix.exe, .\RustPix-Portable-win-x64.zip -Algorithm SHA256
   ```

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
