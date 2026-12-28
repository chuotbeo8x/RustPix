# Quyết định

| Ngày | Quyết định | Lý do | Phương án đã loại |
|---|---|---|---|
| 2026-12-28 | Phát hành bản macOS không ký Apple, một file chung cho chip Apple và Intel | App mã nguồn mở, bản Windows cũng chưa ký | Tài khoản Apple Developer 99 USD/năm; hai file riêng cho từng loại chip |
| 2026-12-28 | Trên macOS, dữ liệu nằm trong `~/Library/Application Support/com.rustpix.app`, ảnh xuất ra `~/Pictures/RustPix_Output` | Cạnh file chạy là bên trong `RustPix.app`, bị thay khi cập nhật và có thể không ghi được | Lưu cạnh file chạy như bản Windows |
| 2026-12-28 | Bỏ hẳn phần ký SignPath, ghi rõ bản phát hành không ký | Chuột chọn không ký. Tài liệu cũ nói đã ký, và bản không ký bị đánh dấu thử nghiệm nên nút kiểm tra bản mới không thấy | Giữ các bước ký để dành |
| 2026-12-28 | Đọc XML qua `xml_reader.rs` | `quick-xml` từ 0.38 cắt chữ tại mỗi `&...;`, còn mã làm sạch cần cả đoạn | Sửa riêng từng chỗ đọc |
| 2026-12-28 | Làm bản đầy đủ công cụ Làm sạch SVG, gồm đổi màu và sao chép mã HTML/React ([đặc tả](features/lam-sach-svg.md)) | Chuột chọn sau khi xem [nghiên cứu](https://claude.ai/artifact/AhTBWtDaZ7vdrLZeXuCFBE) | Bản nhỏ trước; chỉ sửa lỗi đang có |
| 2026-12-28 | Dùng `svgm-core` để rút gọn đường vẽ | Kéo theo khoảng 15 thư viện nhỏ, chạy thử lệch hình ít hơn OXVG | OXVG (174 thư viện, bản chạy thử nặng 19 MB so với 1,2 MB) |
| 2026-12-28 | Gộp đường vẽ ngay từ mức Cân bằng | Không gộp thì bộ Tabler chỉ giảm khoảng 12%, dưới mức 15% trong đặc tả. App vẫn so hình trước khi lưu | Chỉ gộp ở mức Mạnh như đặc tả ban đầu |
