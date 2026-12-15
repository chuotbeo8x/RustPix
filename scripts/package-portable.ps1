param(
    [switch]$SkipBuild,
    [string]$BinaryPath = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
Push-Location $RootDir

try {
    if (-not $SkipBuild) {
        if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
            throw "Khong tim thay 'cargo'. Vui long cai dat Rust (https://rustup.rs/) va Visual Studio C++ Build Tools truoc."
        }

        Write-Host "==> Dang bien dich ban Release toi uu dung luong (opt-level=z, lto=true, strip=true)..." -ForegroundColor Cyan

        $hasTauriCli = $false
        try {
            cargo tauri --version *> $null
            if ($LASTEXITCODE -eq 0) { $hasTauriCli = $true }
        } catch {
            $hasTauriCli = $false
        }

        if ($hasTauriCli) {
            cargo tauri build --no-bundle
        } else {
            Write-Host "Khong tim thay 'cargo-tauri', dung 'cargo build --release'..." -ForegroundColor Yellow
            cargo build --release --manifest-path "src-tauri/Cargo.toml"
        }

        if ($LASTEXITCODE -ne 0) {
            throw "Bien dich that bai voi ma loi $LASTEXITCODE"
        }
    }

    if (-not [string]::IsNullOrWhiteSpace($BinaryPath)) {
        $ExeSource = $BinaryPath
    } else {
        $ExeSource = Join-Path $RootDir "src-tauri\target\release\rustpix.exe"
    }
    if (-not (Test-Path $ExeSource)) {
        throw "Khong tim thay file thuc thi tai: $ExeSource"
    }

    $DistRoot = Join-Path $RootDir "dist"
    $PortableDir = Join-Path $DistRoot "RustPix-Portable-win-x64"
    $ZipPath = Join-Path $DistRoot "RustPix-Portable-win-x64.zip"

    if (Test-Path $PortableDir) {
        Remove-Item -Recurse -Force $PortableDir
    }
    New-Item -ItemType Directory -Force -Path $PortableDir | Out-Null

    $TargetExe = Join-Path $PortableDir "RustPix.exe"
    Copy-Item -Path $ExeSource -Destination $TargetExe -Force

    # Ghi san config.json mac dinh chuan 100% Portable
    $DefaultConfig = @'
{
  "output_format": "original",
  "quality": 80,
  "max_width": null,
  "max_height": null,
  "resize_mode": "fit",
  "crop_aspect": null,
  "auto_trim": false,
  "target_size_kb": null,
  "jpeg_bg_color": "#FFFFFF",
  "rename_pattern": "{name}",
  "preserve_folder_structure": true,
  "output_mode": "dedicated",
  "overwrite_original": false,
  "output_dir": null,
  "png_preset": 2,
  "normalize_srgb": true,
  "preserve_copyright": false,
  "dssim_enabled": false,
  "dssim_target": 0.006,
  "srcset_enabled": false,
  "srcset_widths": [480, 768, 1200],
  "watermark": {
    "enabled": false,
    "mode": "text",
    "text": "© RustPix",
    "image_path": null,
    "position": "bottom-right",
    "opacity": 45,
    "scale_percent": 18,
    "margin_px": 24
  },
  "watch_folder": {
    "enabled": false,
    "folder_path": null,
    "recursive": true
  },
  "http_api": {
    "enabled": false,
    "host": "127.0.0.1",
    "port": 3845
  },
  "minimize_to_tray": true,
  "theme": "system",
  "language": "auto"
}
'@
    Set-Content -Path (Join-Path $PortableDir "config.json") -Value $DefaultConfig -Encoding UTF8

    $PortableNotes = @'
RustPix - 100% Portable Edition (Offline Ready)
===============================================

1. Chay giao dien Desktop:
   Nhan dup vao RustPix.exe. Moi cau hinh se tu dong luu tai file config.json ngay trong thu muc nay.
   Giao dien su dung CSS cuc bo 100% offline, khong can Internet.

2. Chay qua dong lenh (CLI):
   RustPix.exe optimize "C:\path\to\images" --preset web-blog
   RustPix.exe optimize "C:\path\to\photo.jpg" --format avif --quality 75
   RustPix.exe presets
   RustPix.exe serve --port 3845

3. Local HTTP API:
   GET  http://127.0.0.1:3845/health
   GET  http://127.0.0.1:3845/presets
   POST http://127.0.0.1:3845/optimize?format=webp&quality=80  (Body: raw image bytes)
   POST http://127.0.0.1:3845/optimize-paths                   (JSON: {"paths":["..."]})
'@
    Set-Content -Path (Join-Path $PortableDir "README-PORTABLE.txt") -Value $PortableNotes -Encoding UTF8

    foreach ($DocFile in @("LICENSE", "THIRD_PARTY_LICENSES.md", "CODE_SIGNING_POLICY.md")) {
        $SrcDoc = Join-Path $RootDir $DocFile
        if (Test-Path $SrcDoc) {
            Copy-Item -Path $SrcDoc -Destination (Join-Path $PortableDir $DocFile) -Force
        }
    }

    if (Test-Path $ZipPath) {
        Remove-Item -Force $ZipPath
    }
    Compress-Archive -Path "$PortableDir\*" -DestinationPath $ZipPath -Force

    $ShaFile = Join-Path $DistRoot "SHA256SUMS.txt"
    $ExeHash = (Get-FileHash -Path $TargetExe -Algorithm SHA256).Hash.ToLowerInvariant()
    $ZipHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    @(
        "$ExeHash  RustPix.exe"
        "$ZipHash  RustPix-Portable-win-x64.zip"
    ) | Set-Content -Path $ShaFile -Encoding UTF8

    $ExeSizeMb = [Math]::Round((Get-Item $TargetExe).Length / 1MB, 2)
    $ZipSizeMb = [Math]::Round((Get-Item $ZipPath).Length / 1MB, 2)

    Write-Host ""
    Write-Host "Dong goi Portable thanh cong!" -ForegroundColor Green
    Write-Host "  Thu muc Portable : $PortableDir ($ExeSizeMb MB exe)"
    Write-Host "  Goi ZIP Portable : $ZipPath ($ZipSizeMb MB)"
    Write-Host "  SHA-256 Checksums: $ShaFile"
}
finally {
    Pop-Location
}
