**English**: [README.md](README.md) | **Tiếng Việt**

# RustPix — 100% Portable Image Optimizer

Ứng dụng Desktop nén và tối ưu ảnh đa luồng viết bằng **Rust + Tauri v2**, giao diện **HTML/CSS/JS thuần 100% Offline** (không phụ thuộc CDN, song ngữ **Tiếng Việt / English**, hỗ trợ Light/Dark/System theme & Responsive), tích hợp **System Tray**, **CLI**, **Local HTTP API** và đóng gói chuẩn **100% Portable**.

## Tính năng chính

- **100% Portable & 100% Offline**: Cấu hình lưu tại `config.json` cạnh `RustPix.exe`; giao diện thuần HTML/CSS/JS cục bộ hỗ trợ **Tiếng Việt / English**, **Hệ thống / Sáng / Tối** và responsive trên cả cửa sổ hẹp.
- **Đầu ra tách biệt & An toàn mặc định**: Mặc định xuất vào thư mục riêng `RustPix_Output/` (hoặc thư mục do bạn chọn), hỗ trợ chế độ ngang cấp `<tên>_optimized/` và ghi đè atomic; tự động loại trừ thư mục đầu ra khi quét.
- **Quy trình Xem thử tạm → Xác nhận → Nén hàng loạt**:
  - Kéo thả ảnh/thư mục chỉ đưa vào hàng đợi **Chờ nén** và tự chạy **xem thử tạm 1 ảnh trên RAM** để so sánh **Before/After + Live Tuning**.
  - Mọi tác vụ ghi file hàng loạt (`Bắt đầu nén`, `Nén lại tất cả`, `Tạo bộ Favicon`, bật `Watch Folder`, mở `Local HTTP API`) đều hiển thị hộp thoại **xác nhận chi tiết** (số lượng, cấu hình, thư mục đích) trước khi chạy.
  - **Bố cục 6 tab tinh gọn & Công cụ độc lập**: Tách bạch **Tối ưu ảnh**, **Biến đổi & Đầu ra**, **Công cụ** (tạo Favicon/PWA với tên manifest, màu `theme_color`, thư mục xuất riêng + **Soi EXIF/GPS nhanh** hoàn toàn độc lập với cấu hình nén), **Tự động hóa**, **Presets** và **Cài đặt**.
- **Làm sạch SVG**: chọn nhiều file, cả thư mục hoặc dán mã; bỏ phần thừa, mã script và liên kết ra mạng; tự so hình trước khi lưu; sao chép mã SVG, HTML, React.
- **Đa định dạng & Tối ưu sâu**:
  - **JPEG** (`mozjpeg`), **PNG** (`imagequant` + `oxipng`), **WebP** (`webp`), **AVIF** (`ravif` + giải mã thuần Rust `rav1d`/`avif-parse`), **HEIC/HEIF** (`heif-oxide`), **GIF động** (`gif`), **SVG** (`quick-xml` lọc XSS), **BMP/TIFF**.
  - Tự xoay EXIF (`kamadak-exif`), chuẩn hóa ICC $\rightarrow$ **sRGB** (`lcms2`), tự cắt viền (**Auto-Trim**), cắt tỷ lệ (**Crop**), nén theo **Quality / DSSIM / Max KB**, xuất **srcset**, **Favicon**, **Watermark**.
- **Tự động hóa độc lập luồng**: **Clipboard (`Ctrl+V`)**, **Watch Folder (`notify`)** cho phép ghim Preset & thư mục xuất riêng, **Local HTTP API (`tiny_http`)** bảo vệ bằng **Bearer Token** (hỗ trợ `default_preset_id`, tham số tắt nhanh `watermark=0`, `auto_trim=0`, `crop=none`, `dssim=0`, `target_kb=0`, opt-in `/optimize-paths`), **System Tray**, **Single-Instance**, **Menu chuột phải Windows Explorer (HKCU)** và **CLI (`clap`)** hỗ trợ `--clean` và `--no-*` (kèm khóa đường dẫn toàn tiến trình chống xung đột ghi file).

## Tự Build & Đóng gói từ mã nguồn

Yêu cầu máy Windows đã cài **Rust**, **Visual Studio C++ Build Tools** và **Windows SDK** (cài thêm **NASM** nếu muốn bật tăng tốc AVX2/SIMD qua `--features nasm-simd`):

```powershell
# Chạy unit tests, lint Rust & kiểm tra frontend
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
node scripts/check-frontend.mjs

# Chạy thử GUI dev
cargo tauri dev

# Đóng gói bản 100% Portable (tự bật nasm-simd nếu phát hiện NASM trên PATH)
powershell -ExecutionPolicy Bypass -File .\scripts\package-portable.ps1
```

### macOS

Cần **Rust**, **Xcode Command Line Tools** và **Node.js**. Lệnh dưới tạo một app chạy trên cả chip Apple lẫn Intel (macOS 11 trở lên):

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npx @tauri-apps/cli@2 build --target universal-apple-darwin --bundles app,dmg
```

Bản macOS không ký bằng tài khoản Apple Developer. Lần đầu mở, macOS sẽ chặn: vào **Cài đặt hệ thống → Quyền riêng tư & Bảo mật** rồi bấm **Vẫn mở**. Cài đặt và model AI nằm trong `~/Library/Application Support/com.rustpix.app`, ảnh xuất ra nằm trong `~/Pictures/RustPix_Output`.

Các bản phát hành chính thức được build tự động từ mã nguồn sạch trên GitHub Actions (`windows-latest`, `macos-latest`) qua [.github/workflows/build-portable.yml](.github/workflows/build-portable.yml). Xem quy trình đảm bảo toàn vẹn build tại [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) và hướng dẫn kiểm tra chữ ký / `SHA256SUMS.txt` tại [SECURITY.md](SECURITY.md).

## Kiến trúc thư mục

```text
RustPix/
├── LICENSE                     # GNU AGPL-3.0-or-later
├── README.md                   # Tài liệu mặc định (English)
├── README.vi.md                # Tài liệu tiếng Việt
├── CODE_SIGNING_POLICY.md      # Chính sách ký số SignPath Foundation & Privacy Policy
├── THIRD_PARTY_LICENSES.md     # Bảng giấy phép các crate Rust sử dụng
├── SECURITY.md                 # Hướng dẫn kiểm tra chữ ký, lớp bảo mật & báo cáo lỗ hổng
├── CONTRIBUTING.md             # Hướng dẫn đóng góp mã nguồn
├── .github/workflows/
│   └── build-portable.yml      # CI/CD fmt, clippy, check-frontend, test & đóng gói Portable Windows
├── scripts/
│   ├── check-frontend.mjs      # Kiểm tra cú pháp JS, CSP offline, khớp khóa EN/VI & tương phản WCAG AA
│   └── package-portable.ps1    # Script đóng gói Portable (.exe + config.json + LICENSE + SHA256SUMS)
├── ui/                         # Frontend ES Modules thuần 100% Offline (WCAG AA + strict CSP)
│   ├── logo.png                # Icon & favicon ứng dụng
│   ├── theme-init.js           # Khởi tạo sớm Light/Dark tránh nháy giao diện
│   ├── i18n.js                 # Bộ từ điển song ngữ Tiếng Việt / English offline
│   ├── ui-kit.js               # Custom Select ARIA, Focus Trap, Dialog & Toast module
│   ├── styles.css              # Design system Light/Dark & Responsive
│   ├── index.html
│   └── js/                     # Các ES module tách lớp (state, theme-lang, results-table, compare, exif, tools, presets, automation, watermark, main)
└── src-tauri/
    ├── Cargo.toml              # Release tối ưu dung lượng (opt-level="z" + codec opt-level=3) & feature nasm-simd
    ├── build.rs
    ├── tauri.conf.json         # Cấu hình Tauri v2 (CSP offline nghiêm ngặt, minWidth: 640)
    ├── capabilities/
    │   └── default.json        # Quyền core, event, webview, window, dialog
    ├── icons/                  # Bộ icon PNG, ICO, ICNS
    └── src/
        ├── main.rs             # Dual-mode entrypoint: GUI (không tham số) / CLI (có tham số)
        ├── lib.rs              # Tauri Builder, single-instance, Tray động, WatchManager & ApiManager
        ├── config.rs           # Cấu hình 100% Portable (atomic save), tách kênh thực thi, CSPRNG token & OutputMode
        ├── avif_dec.rs         # Bộ giải mã AVIF thuần Rust giới hạn kích thước (rav1d + avif-parse + yuv)
        ├── color.rs            # Giải mã đa định dạng (gồm AVIF, HEIC/HEIF) & chuẩn hóa ICC -> sRGB (lcms2)
        ├── visual.rs           # Tự nhận diện Photo/Graphic & dò ngưỡng DSSIM (dssim-core)
        ├── watermark.rs        # Chèn Watermark chữ (ab_glyph) hoặc ảnh logo có LRU cache
        ├── gif_opt.rs          # Nén GIF động giữ animation, transparency & disposal clearance
        ├── svg_clean.rs        # Công cụ Làm sạch SVG: 3 mức, đổi màu theo chữ, khung hình (svgm-core)
        ├── svg_opt.rs          # Lọc XSS & minify SVG bằng quick-xml
        ├── favicon.rs          # Tạo bộ Web/PWA Favicon (favicon.ico, PNGs, site.webmanifest)
        ├── shell_ext.rs        # Đăng ký menu chuột phải Windows Explorer (HKCU)
        ├── processor/          # Pipeline tách module (paths + khóa ghi đồng thời, transforms, encoders, metadata, PreviewCache)
        ├── clipboard.rs        # Dán & copy ngược ảnh Clipboard (arboard)
        ├── watcher.rs          # Watch Folder chạy ngầm (notify) hỗ trợ ghim Preset & thư mục xuất riêng
        ├── api.rs              # Local HTTP API (tiny_http) với Bearer Token, default_preset_id & tham số tắt nhanh
        ├── cli.rs              # Chế độ dòng lệnh (clap) + --clean, --no-*, --output-dir, --resize-mode, default-config
        └── commands.rs         # Tauri Commands + PreviewCache + CancelManager + Token management
```

## Giấy phép, Quyền riêng tư & Ký số

- **Giấy phép**: Dự án phát hành theo giấy phép **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)** — xem toàn văn tại [LICENSE](LICENSE) và danh sách thư viện bên thứ ba tại [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
- **Chính sách quyền riêng tư**: RustPix xử lý ảnh **100% cục bộ trên máy người dùng**, không thu thập telemetry/analytics và không tải ảnh lên bất kỳ máy chủ nào (chi tiết trong [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md#4-privacy-policy)).
- **Chính sách ký số**: Free code signing provided by SignPath.io, certificate by SignPath Foundation. Áp dụng cho các bản phát hành chính thức được ký số trên GitHub Releases; xem chi tiết quản trị ký số và cách kiểm tra tại [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) và [SECURITY.md](SECURITY.md) ([SignPath.io](https://signpath.io) / [SignPath Foundation](https://signpath.org)).
