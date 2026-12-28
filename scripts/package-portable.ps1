param(
    [switch]$SkipBuild,
    [string]$BinaryPath = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
Push-Location $RootDir

$Utf8NoBom = [System.Text.UTF8Encoding]::new($false)
function Write-Utf8NoBom {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$Content
    )
    [System.IO.File]::WriteAllText($Path, $Content, $Utf8NoBom)
}

try {
    if (-not $SkipBuild) {
        if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
            throw "Khong tim thay 'cargo'. Vui long cai dat Rust (https://rustup.rs/) va Visual Studio C++ Build Tools truoc."
        }

        $FeatureArgs = @()
        if (Get-Command nasm -ErrorAction SilentlyContinue) {
            Write-Host "==> Phat hien NASM tren PATH: bat '--features nasm-simd' (AVX2/SIMD codecs)..." -ForegroundColor DarkCyan
            $FeatureArgs = @("--features", "nasm-simd")
        } else {
            Write-Host "==> Dang bien dich ban Release toi uu dung luong (opt-level=z, lto=true, strip=true)..." -ForegroundColor Cyan
        }

        $hasTauriCli = $false
        try {
            cargo tauri --version *> $null
            if ($LASTEXITCODE -eq 0) { $hasTauriCli = $true }
        } catch {
            $hasTauriCli = $false
        }

        if ($hasTauriCli) {
            cargo tauri build --no-bundle @FeatureArgs
        } else {
            Write-Host "Khong tim thay 'cargo-tauri', dung 'cargo build --release'..." -ForegroundColor Yellow
            cargo build --release --manifest-path "src-tauri/Cargo.toml" @FeatureArgs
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

    # Sinh config.json mac dinh sach bang `RustPix.exe default-config` (api_token rong de app tu sinh per-install)
    $FallbackConfig = @'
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
    "port": 3845,
    "api_token": "",
    "allow_paths_endpoint": false
  },
  "minimize_to_tray": true,
  "theme": "system",
  "language": "auto"
}
'@

    $ConfigJsonText = $null
    try {
        $CliOut = & $TargetExe default-config 2>$null
        if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace(($CliOut -join "`n"))) {
            $ConfigJsonText = ($CliOut -join "`n").TrimEnd() + "`n"
        }
    } catch {
        $ConfigJsonText = $null
    }
    if ([string]::IsNullOrWhiteSpace($ConfigJsonText)) {
        $ConfigJsonText = $FallbackConfig.TrimEnd() + "`n"
    }
    Write-Utf8NoBom -Path (Join-Path $PortableDir "config.json") -Content $ConfigJsonText

    $PortableNotes = @'
RustPix - 100% Portable Edition (Offline Ready)
===============================================

1. Chay giao dien Desktop:
   Nhan dup vao RustPix.exe. Moi cau hinh se tu dong luu tai file config.json ngay trong thu muc nay.
   Giao dien su dung HTML/CSS/JS cuc bo 100% offline, khong can Internet.

2. Chay qua dong lenh (CLI):
   RustPix.exe optimize "C:\path\to\images" --preset web-blog
   RustPix.exe optimize "C:\path\to\photo.jpg" --format avif --quality 75 --output-mode sibling
   RustPix.exe optimize "C:\path\to\photo.png" --png-preset 4 --output-dir "C:\out"
   RustPix.exe presets
   RustPix.exe default-config
   RustPix.exe serve --port 3845

3. Local HTTP API (mac dinh chi lang nghe loopback 127.0.0.1 va bat buoc Bearer Token):
   Token duoc tu dong sinh lan dau trong config.json (http_api.api_token) hoac xem trong tab Automation.
   GET  http://127.0.0.1:3845/health
   GET  http://127.0.0.1:3845/presets                         (Header: Authorization: Bearer <TOKEN>)
   POST http://127.0.0.1:3845/optimize?format=webp&quality=80  (Body: raw image bytes + Bearer Token)
   POST http://127.0.0.1:3845/optimize-paths                   (Can bat allow_paths_endpoint=true + Bearer Token)
'@
    Write-Utf8NoBom -Path (Join-Path $PortableDir "README-PORTABLE.txt") -Content ($PortableNotes.TrimEnd() + "`n")

    foreach ($DocFile in @("LICENSE", "THIRD_PARTY_LICENSES.md", "PRIVACY.md")) {
        $SrcDoc = Join-Path $RootDir $DocFile
        if (Test-Path $SrcDoc) {
            Copy-Item -Path $SrcDoc -Destination (Join-Path $PortableDir $DocFile) -Force
        }
    }

    node (Join-Path $PSScriptRoot "generate-notices.mjs") (Join-Path $PortableDir "THIRD_PARTY_NOTICES.txt")
    if ($LASTEXITCODE -ne 0) {
        throw "Khong tao duoc THIRD_PARTY_NOTICES.txt (can Node.js va cargo)."
    }

    if (Test-Path $ZipPath) {
        Remove-Item -Force $ZipPath
    }
    Compress-Archive -Path "$PortableDir\*" -DestinationPath $ZipPath -Force

    $ShaFile = Join-Path $DistRoot "SHA256SUMS.txt"
    $ExeHash = (Get-FileHash -Path $TargetExe -Algorithm SHA256).Hash.ToLowerInvariant()
    $ZipHash = (Get-FileHash -Path $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $ShaContent = "$ExeHash  RustPix.exe`n$ZipHash  RustPix-Portable-win-x64.zip`n"
    Write-Utf8NoBom -Path $ShaFile -Content $ShaContent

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
