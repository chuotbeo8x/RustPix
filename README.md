# RustPix — 100% Portable Image Optimizer

Ứng dụng Desktop nén và tối ưu ảnh đa luồng viết bằng **Rust + Tauri v2**, giao diện **HTML/CSS/JS thuần 100% Offline** (không phụ thuộc CDN), tích hợp **System Tray**, **CLI**, **Local HTTP API** và đóng gói chuẩn **100% Portable**.

## Kiến trúc thư mục

```text
RustPix/
├── .gitignore
├── README.md
├── .github/workflows/
│   └── build-portable.yml      # CI/CD tự động test & đóng gói RustPix-Portable-win-x64.zip
├── scripts/
│   └── package-portable.ps1    # Script đóng gói bản Portable (.exe + config.json + .zip)
├── ui/                         # Frontend thuần 100% Offline (HTML/CSS/JS, không dùng CDN)
│   ├── logo.png                # Icon & favicon ứng dụng
│   ├── offline.css             # CSS tiện ích cục bộ (thay thế Tailwind CDN)
│   ├── styles.css
│   ├── index.html
│   └── app.js
└── src-tauri/
    ├── Cargo.toml              # Release tối ưu dung lượng (opt-level="z", lto=true, strip=true)
    ├── build.rs
    ├── tauri.conf.json         # Cấu hình Tauri v2 (withGlobalTauri: true)
    ├── capabilities/
    │   └── default.json        # Quyền core, event, webview, window, dialog
    ├── icons/                  # Bộ icon PNG, ICO, ICNS
    └── src/
        ├── main.rs             # Dual-mode entrypoint: GUI (không tham số) / CLI (có tham số)
        ├── lib.rs              # Khởi tạo Tauri Builder, System Tray, WatchManager & ApiManager
        ├── config.rs           # Cấu hình 100% Portable (config.json cạnh file .exe)
        ├── color.rs            # Giải mã metadata & chuẩn hóa màu ICC -> sRGB (lcms2)
        ├── visual.rs           # Tự nhận diện Photo/Graphic & dò ngưỡng DSSIM (dssim-core)
        ├── watermark.rs        # Chèn Watermark chữ (ab_glyph) hoặc ảnh logo
        ├── gif_opt.rs          # Nén GIF động giữ animation, transparency & delta frames
        ├── svg_opt.rs          # Dọn rác & minify SVG bằng quick-xml
        ├── processor.rs        # Pipeline xử lý file & in-memory (JPEG/PNG/WebP/AVIF/GIF/SVG)
        ├── clipboard.rs        # Dán & copy ngược ảnh Clipboard (arboard)
        ├── watcher.rs          # Watch Folder chạy ngầm (notify) + chống lặp vô hạn
        ├── api.rs              # Local HTTP API (tiny_http) cho GUI & headless server
        ├── cli.rs              # Chế độ dòng lệnh (clap)
        └── commands.rs         # Tauri Commands + CancelManager + Reveal in Explorer
```

## Tính năng đầy đủ

- **100% Portable & 100% Offline**: Cấu hình lưu tại `config.json` cạnh file `.exe`; toàn bộ giao diện sử dụng CSS cục bộ (`ui/offline.css`), chạy mượt kể cả khi không có Internet.
- **Đa định dạng & Tối ưu sâu**:
  - **JPEG** (`mozjpeg`), **PNG** (`imagequant` + `oxipng`), **WebP** (`webp`), **AVIF** (`ravif` pure-Rust), **GIF động** (`gif` + delta bounding box), **SVG** (`quick-xml`).
  - Xoay pixel theo EXIF Orientation (`kamadak-exif`), chuẩn hóa ICC $\rightarrow$ **sRGB** (`lcms2`), tùy chọn **giữ Copyright / Tác giả** (`preserve_copyright`).
  - Tự nhận diện **Photo / Graphic**, tìm kiếm nhị phân ngưỡng sai lệch thị giác **DSSIM** (`dssim-core`), xuất bộ ảnh **srcset**, chèn **Watermark** chữ/logo, và modal so sánh **Before / After + Zoom & Pan**.
- **Tự động hóa Workflow**:
  - **Clipboard (`Ctrl+V`)**: Nén ngay ảnh trong Clipboard và copy ngược lại kết quả; hỗ trợ nút **Copy** và **Mở** thư mục trên từng dòng.
  - **Watch Folder (`notify`)** & **Local HTTP API (`tiny_http`)** chạy ngầm.
  - **System Tray**: Thu gọn xuống khay hệ thống khi đóng cửa sổ (`minimize_to_tray`), kèm menu chuột phải (*Mở RustPix / Dán & nén ảnh Clipboard / Bật-Tắt Watch Folder / Thoát hoàn toàn*).
  - **Nút Hủy** dừng batch lớn tức thì (`CancelManager`).
  - **Ngăn trượt Presets**: **Web Blog**, **Email**, **Lưu trữ** + preset tùy chỉnh.
  - **CLI (`clap`)**: `optimize`, `serve`, `presets` tích hợp ngay trong `RustPix.exe`.

## Chạy thử, Test & Đóng gói Portable

### 1. Build trực tiếp trên máy Windows (đã cài Rust + Visual Studio C++ Build Tools + Windows SDK)
```powershell
# Chạy unit tests
cargo test --manifest-path src-tauri/Cargo.toml

# Chạy thử GUI dev
cargo tauri dev

# Đóng gói bản 100% Portable (.exe + config.json + .zip)
powershell -ExecutionPolicy Bypass -File .\scripts\package-portable.ps1
```

### 2. Build tự động qua GitHub Actions (không cần cài Rust/SDK trên máy cá nhân)
- Đẩy repo lên GitHub: workflow [.github/workflows/build-portable.yml](file:///d:/chuotbeo8x/RustPix/.github/workflows/build-portable.yml) sẽ tự động chạy `cargo test`, biên dịch `--features tauri/custom-protocol`, đóng gói và xuất artifact **`RustPix-Portable-win-x64.zip`**.
