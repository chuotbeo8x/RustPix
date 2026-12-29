# Tiến độ

## Đang dở
- Dùng thử bản macOS trên máy Mac thật (file DMG do GitHub Actions tạo).
- Dùng thử công cụ Làm sạch SVG trong app Windows ([đặc tả](features/lam-sach-svg.md)).
- Dùng thử công cụ Cắt giấy tờ với ảnh chụp giấy tờ thật trên Windows và Mac ([đặc tả](features/cat-giay-to.md)).

## Việc tiếp theo
- Gộp nhiều icon thành một file, xuất SVG ra PNG/WebP (khi công cụ được dùng nhiều).

## Đã xong
- 2026-12-29: Công cụ Cắt giấy tờ: tìm bốn góc, nắn thẳng, tự xoay, chỉnh góc bằng tay, lưu JPG/PNG/PDF hàng loạt.
- 2026-12-28: Nâng thư viện (`tract-onnx`, `oxipng`, `walkdir`, `base64`, `sha2`). Sửa lỗi xoá nền AI không nạp được model.
- 2026-12-28: Đưa repo về chuẩn open source: tài liệu đúng thực tế, giấy phép thư viện đầy đủ, mẫu báo lỗi, nâng `quick-xml`.
- 2026-12-28: Công cụ Làm sạch SVG: nhiều file, dán mã, 3 mức, tự so hình, đổi màu, sao chép mã.
- 2026-12-28: Sửa các lỗi làm hỏng hình khi nén SVG (đường cong viết gọn, hình thu nhỏ, `@media`, file Illustrator cũ).
