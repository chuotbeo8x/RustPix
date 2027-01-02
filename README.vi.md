**English**: [README.md](README.md) | **Tiếng Việt**

# RustPix — 100% Portable Image Optimizer

[![Bản phát hành mới nhất](https://img.shields.io/github/v/release/chuotbeo8x/RustPix)](https://github.com/chuotbeo8x/RustPix/releases/latest)
[![Build](https://github.com/chuotbeo8x/RustPix/actions/workflows/build-portable.yml/badge.svg?branch=main)](https://github.com/chuotbeo8x/RustPix/actions/workflows/build-portable.yml?query=branch%3Amain)
[![Giấy phép: AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-blue)](LICENSE)
[![Nền tảng: Windows và macOS](https://img.shields.io/badge/platform-Windows%20%7C%20macOS-lightgrey)](https://github.com/chuotbeo8x/RustPix/releases/latest)

Ứng dụng Desktop nén và tối ưu ảnh đa luồng viết bằng **Rust + Tauri v2**, giao diện **HTML/CSS/JS thuần 100% Offline** (không phụ thuộc CDN, song ngữ **Tiếng Việt / English**, hỗ trợ Light/Dark/System theme & Responsive), tích hợp **System Tray**, **CLI**, **Local HTTP API** và đóng gói chuẩn **100% Portable**.

![Màn hình chính của RustPix](docs/images/screenshot-vi.png)

## Tải về

**Windows**: tải `RustPix-Portable-win-x64.zip` ở [bản phát hành mới nhất](https://github.com/chuotbeo8x/RustPix/releases/latest), giải nén rồi mở `RustPix.exe`. Không cần cài đặt.

**macOS 11 trở lên** (chip Apple và Intel): các bản sau 0.2.0 có kèm `RustPix-macOS-universal.dmg`. Mở file rồi kéo RustPix vào Applications. Lần đầu mở, macOS sẽ chặn: vào **Cài đặt hệ thống → Quyền riêng tư & Bảo mật** rồi bấm **Vẫn mở**. Cài đặt nằm trong `~/Library/Application Support/com.rustpix.app`, ảnh xuất ra nằm trong `~/Pictures/RustPix_Output`.

**Cập nhật**: mở **Cài đặt**, bấm **Kiểm tra phiên bản mới** rồi bấm **Cập nhật**. Cài đặt được giữ nguyên. Bản 0.3.0 trở về trước cần tải tay thêm một lần: trên Windows, giải nén ZIP mới đè lên thư mục cũ, nhưng giữ lại `config.json` của bạn nếu trong ZIP có file này.

Bản phát hành không được ký số, nên Windows SmartScreen có thể cảnh báo ở lần mở đầu. Xem cách kiểm tra file tải về tại [SECURITY.md](SECURITY.md#verifying-a-download).

## Tính năng chính

- **100% Portable & 100% Offline**: Cấu hình lưu tại `config.json` cạnh `RustPix.exe`; giao diện thuần HTML/CSS/JS cục bộ hỗ trợ **Tiếng Việt / English**, **Hệ thống / Sáng / Tối** và responsive trên cả cửa sổ hẹp.
- **Đầu ra tách biệt & An toàn mặc định**: Mặc định xuất vào thư mục riêng `RustPix_Output/` (hoặc thư mục do bạn chọn), hỗ trợ chế độ ngang cấp `<tên>_optimized/` và ghi đè atomic; tự động loại trừ thư mục đầu ra khi quét.
- **Quy trình Xem thử tạm → Xác nhận → Nén hàng loạt**:
  - Kéo thả ảnh/thư mục chỉ đưa vào hàng đợi **Chờ nén** và tự chạy **xem thử tạm 1 ảnh trên RAM** để so sánh **Before/After + Live Tuning**.
  - Mọi tác vụ ghi file hàng loạt (`Bắt đầu nén`, `Nén lại tất cả`, `Tạo bộ Favicon`, bật `Watch Folder`, mở `Local HTTP API`) đều hiển thị hộp thoại **xác nhận chi tiết** (số lượng, cấu hình, thư mục đích) trước khi chạy.
  - **Bố cục 6 tab tinh gọn & Công cụ độc lập**: Tách bạch **Tối ưu ảnh**, **Biến đổi & Đầu ra**, **Công cụ** (tạo Favicon/PWA với tên manifest, màu `theme_color`, thư mục xuất riêng + **Soi EXIF/GPS nhanh** hoàn toàn độc lập với cấu hình nén), **Tự động hóa**, **Presets** và **Cài đặt**.
- **Cắt giấy tờ**: tìm CCCD, hộ chiếu, bằng lái, thẻ ngân hàng hoặc trang giấy trong ảnh chụp, nắn thẳng ở độ phân giải gốc, lưu JPG, PNG hoặc PDF, một hay nhiều ảnh một lúc. Khi viền chưa chắc chắn, app chờ bạn xem lại bốn góc rồi mới lưu. Chạy ngay trên máy bằng OpenCV kèm sẵn.
- **Làm sạch SVG**: chọn nhiều file, cả thư mục hoặc dán mã; bỏ phần thừa, mã script và liên kết ra mạng; tự so hình trước khi lưu; sao chép mã SVG, HTML, React.
- **Đa định dạng & Tối ưu sâu**:
  - **JPEG** (`mozjpeg`), **PNG** (`imagequant` + `oxipng`), **WebP** (`webp`), **AVIF** (`ravif` + giải mã thuần Rust `rav1d`/`avif-parse`), **HEIC/HEIF** (`heif-oxide`), **GIF động** (`gif`), **SVG** (`quick-xml` lọc XSS), **BMP/TIFF**.
  - Tự xoay EXIF (`kamadak-exif`), chuẩn hóa ICC $\rightarrow$ **sRGB** (`lcms2`), tự cắt viền (**Auto-Trim**), cắt tỷ lệ (**Crop**), nén theo **Quality / DSSIM / Max KB**, xuất **srcset**, **Favicon**, **Watermark**.
- **AI Studio (tuỳ chọn)**: Xoá phông nền (U2Netp) và phóng to 2x/4x (Real-ESRGAN) chạy bằng CPU trên máy bạn. Mỗi model khoảng 5 MB, chỉ tải khi bạn bấm Tải, sau đó dùng được khi không có mạng.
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

Cần **Rust**, **Xcode Command Line Tools** và **Node.js**. Lệnh dưới tạo một app chạy trên cả chip Apple lẫn Intel:

```bash
./scripts/package-macos.sh
```

Các bản phát hành chính thức được build tự động từ mã nguồn sạch trên GitHub Actions (`windows-latest`, `macos-latest`) qua [.github/workflows/build-portable.yml](.github/workflows/build-portable.yml). Xem cách kiểm tra file tải về bằng mã kiểm tra đi kèm tại [SECURITY.md](SECURITY.md#verifying-a-download).

## Kiến trúc thư mục

```text
RustPix/
├── LICENSE                     # GNU AGPL-3.0-or-later
├── README.md                   # Tài liệu mặc định (English)
├── README.vi.md                # Tài liệu tiếng Việt
├── PRIVACY.md                  # App lưu gì và khi nào dùng mạng
├── CHANGELOG.md                # Thay đổi của từng bản phát hành
├── CODE_OF_CONDUCT.md          # Quy tắc ứng xử (Contributor Covenant 2.1)
├── THIRD_PARTY_LICENSES.md     # Bảng giấy phép các crate Rust sử dụng
├── SECURITY.md                 # Hướng dẫn kiểm tra chữ ký, lớp bảo mật & báo cáo lỗ hổng
├── CONTRIBUTING.md             # Hướng dẫn đóng góp mã nguồn
├── .github/workflows/
│   └── build-portable.yml      # CI/CD fmt, clippy, check-frontend, test, đóng gói ZIP Windows & DMG macOS
├── scripts/
│   ├── check-frontend.mjs      # Kiểm tra cú pháp JS, CSP offline, khớp khóa EN/VI & tương phản WCAG AA
│   ├── test-doc-detect.mjs     # Kiểm tra phần tìm giấy tờ trên ảnh dựng
│   ├── build-opencv-js.sh      # Tạo lại file OpenCV gọn trong ui/vendor
│   ├── package-macos.sh        # Script đóng gói macOS (app chung cho hai loại chip + giấy phép + DMG)
│   ├── smoke-test-macos.sh     # Mở thử app từ file DMG
│   └── package-portable.ps1    # Script đóng gói Portable (.exe + LICENSE + SHA256SUMS)
├── ui/                         # Frontend ES Modules thuần 100% Offline (WCAG AA + strict CSP)
│   ├── logo.png                # Icon & favicon ứng dụng
│   ├── theme-init.js           # Khởi tạo sớm Light/Dark tránh nháy giao diện
│   ├── i18n.js                 # Bộ từ điển song ngữ Tiếng Việt / English offline
│   ├── ui-kit.js               # Custom Select ARIA, Focus Trap, Dialog & Toast module
│   ├── styles.css              # Design system Light/Dark & Responsive
│   ├── index.html
│   ├── vendor/                 # Bản OpenCV gọn dùng để tìm giấy tờ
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
        ├── doc_crop.rs         # Công cụ Cắt giấy tờ: nắn thẳng, chỉnh ảnh, JPG/PNG/PDF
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

## Giấy phép & Quyền riêng tư

- **Giấy phép**: Copyright (C) 2026 chuotbeo8x và những người đóng góp cho RustPix. Phần mềm mã nguồn mở theo giấy phép **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)**. Xem toàn văn tại [LICENSE](LICENSE) và các thư viện được dùng tại [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
- **Quyền riêng tư**: Ảnh được xử lý **ngay trên máy bạn**, không tải lên đâu cả và không thu thập dữ liệu sử dụng. RustPix chỉ lên mạng khi bạn kiểm tra bản mới hoặc tải model AI, xem [PRIVACY.md](PRIVACY.md).

## Đóng góp

Bạn có thể báo lỗi hoặc gửi pull request, viết bằng tiếng Việt cũng được. Xem [CONTRIBUTING.md](CONTRIBUTING.md) và [quy tắc ứng xử](CODE_OF_CONDUCT.md).
