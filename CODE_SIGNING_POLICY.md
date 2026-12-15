# Code Signing Policy — RustPix

Free code signing provided by SignPath.io, certificate by SignPath Foundation.

## 1. Purpose & Scope

This policy governs the cryptographic code signing of official Windows release binaries distributed by the **RustPix** open source project (`https://github.com/chuotbeo8x/RustPix`).

Signing applies strictly to **first-party RustPix binaries** (`RustPix.exe`) built directly from this repository. Upstream third-party binaries or unrelated executables are never bundled or signed under RustPix's identity.

## 2. Team Roles & Responsibilities

Per SignPath Foundation governance requirements, repository responsibilities are assigned as follows:

- **Authors / Committers**: `@chuotbeo8x` (Hoang Giap) — authorized to author and commit source code to the repository.
- **Reviewers**: `@chuotbeo8x` (Hoang Giap) — required to review pull requests and verify changes before merge into `main`.
- **Approvers**: `@chuotbeo8x` (Hoang Giap) — authorized to approve release signing requests in SignPath for tagged releases (`v*`).

External contributions must be submitted via Pull Request to `main` and reviewed before being included in any signed release.

## 3. Build & Release Integrity

All officially signed releases must satisfy the following integrity controls:

1. **Public Source Repository**: All source code and build workflows are publicly auditable at `https://github.com/chuotbeo8x/RustPix` under the **GNU AGPL-3.0-or-later** license.
2. **Official GitHub-Hosted Runners Only**: Unsigned release executables are built exclusively on official GitHub-hosted `windows-latest` runners via [.github/workflows/build-portable.yml](.github/workflows/build-portable.yml) (no self-hosted runners).
3. **Tag-Based Release Signing**: Automated signing requests are triggered only from version tags (`refs/tags/v*`) and verified by SignPath's artifact origin attestation before signing.
4. **Checksum Verification**: Every signed `RustPix-Portable-win-x64.zip` release is accompanied by `SHA256SUMS.txt` containing the SHA-256 digests of both `RustPix.exe` and the release archive.

## 4. Privacy Policy

**RustPix** operates **100% locally and offline**:

- Images, metadata, EXIF tags, Watermarks, and configuration (`config.json`) are processed strictly on the user's device and are never uploaded or transmitted to any external server.
- RustPix contains **zero** telemetry, crash reporters, analytics, or advertising SDKs.
- Network activity occurs **only** when explicitly initiated by the user:
  1. Clicking **"Kiểm tra phiên bản mới"** (*Check for updates*) in Settings, which sends a read-only `GET` request to the public GitHub Releases API (`https://api.github.com/repos/chuotbeo8x/RustPix/releases/latest`).
  2. Manually enabling the optional **Local HTTP API**, which binds only to `127.0.0.1` (loopback) by default.
- Official release binaries and signing audit metadata do not collect or transmit personal user data. For questions or privacy concerns, contact `hoanggiap@gmail.com`.
