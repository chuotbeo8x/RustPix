# Làm sạch SVG

Trạng thái: **đã làm xong, chờ dùng thử trên Windows**. Duyệt ngày 28/12/2026.

## 1. Mục tiêu
Người làm web hoặc thiết kế có icon, logo xuất từ Figma, Illustrator hay Inkscape. Họ muốn bỏ phần thừa mà hình không đổi, rồi lấy file gọn hoặc đoạn mã để dùng ngay.

## 2. Phạm vi
**Bản này có:**
- Thêm SVG bằng cách chọn file, chọn thư mục, hoặc dán mã.
- Ba mức: An toàn, Cân bằng (chọn sẵn), Mạnh.
- Xem trước và sau, kèm dung lượng.
- Tự so hình trước khi lưu.
- Danh sách những gì đã bỏ.
- Đổi màu theo chữ, bổ sung khung hình thiếu.
- Sao chép mã SVG, HTML, React.

**Bản này chưa có:** gộp nhiều icon thành một file, xuất ra PNG/WebP, vẽ hay sửa hình, chỉnh từng tuỳ chọn nén nhỏ.

## 3. Cách dùng
1. Mở **Công cụ** → **Làm sạch SVG** (một mục mới cạnh các mục đang có).
2. Bấm **Chọn SVG**, **Chọn thư mục** hoặc **Dán mã**. Danh sách file hiện ra.
3. Chọn mức làm sạch. Bật thêm tuỳ chọn nếu cần.
4. Bấm vào một file để xem hình trước và sau, dung lượng, và những gì sẽ bỏ.
5. Bấm **Lưu file sạch**. File mới nằm trong thư mục `RustPix_SVG` cạnh file gốc, hoặc thư mục bạn chọn.
6. Cần mã thì bấm **Sao chép mã** rồi chọn SVG, HTML hoặc React.

| Mức | Làm gì |
|---|---|
| An toàn | Bỏ chú thích, dữ liệu của phần mềm vẽ, mã nguy hiểm. Không đụng vào đường vẽ |
| Cân bằng | Thêm: rút gọn số và đường vẽ, gộp đường vẽ giống nhau, bỏ phần không dùng tới |
| Mạnh | Thêm: rút gọn số nhiều hơn |

| Tuỳ chọn | Mặc định | Làm gì |
|---|---|---|
| Bỏ liên kết ra mạng | Bật | Bỏ ảnh và phông tải từ bên ngoài. Liên kết bấm được vẫn giữ |
| Giữ tên tác giả | Tắt | Giữ thông tin bản quyền trong file |
| Đổi màu theo chữ | Tắt | Icon một màu sẽ theo màu chữ của trang. Icon nhiều màu được giữ nguyên và báo rõ |
| Bổ sung khung hình | Bật | Thêm khung từ chiều rộng, cao để icon phóng to đúng |

## 4. Các tình huống khác
- **Chưa có file:** hiện câu mời và nút Chọn SVG.
- **Hình bị lệch sau khi làm sạch:** thử lại với số chi tiết hơn, rồi tới mức An toàn. Vẫn lệch thì giữ bản gốc và ghi "Giữ bản gốc".
- **File không giảm được:** giữ bản gốc, trừ khi có mã nguy hiểm hoặc liên kết ra mạng đã bị bỏ.
- **File hỏng:** ghi lỗi ở đúng dòng file đó, các file khác vẫn chạy tiếp.
- **Bỏ mã nguy hiểm, liên kết ra mạng, hoặc đổi màu làm hình khác đi:** đây là thay đổi có chủ ý, nên app báo rõ và chỉ so hình sau khi đã tính các thay đổi này.
- **SVG có chuyển động:** chỉ dùng mức An toàn, vì app chỉ so được hình đứng yên.

## 5. Quy tắc
- Không ghi đè file gốc. Trùng tên thì thêm số phía sau.
- Mỗi file tối đa 20 MB, mỗi lần tối đa 1.000 file.
- So hình ở 3 cỡ: 64, 256 và 1024 điểm ảnh, trên nền sáng và nền tối. Một điểm ảnh tính là lệch khi màu khác hơn 48 trên 255. Lệch quá 0,1% số điểm ảnh ở bất kỳ lần so nào là không đạt.
- Mã nguy hiểm luôn bị bỏ ở cả ba mức, không tắt được.
- Tiêu đề và mô tả dành cho người khiếm thị luôn được giữ.
- Mọi việc chạy trên máy, không gửi file đi đâu.

## 6. Thông tin cần lưu
Chỉ lưu mức đã chọn, các tuỳ chọn và thư mục xuất. Không lưu nội dung SVG. Không có thông tin nhạy cảm.

## 7. Chữ chính trên màn hình
| Chỗ | Tiếng Việt | English |
|---|---|---|
| Tiêu đề | Làm sạch SVG | Clean SVG |
| Mô tả | Bỏ phần thừa trong SVG, giữ nguyên hình. | Remove what SVG files don't need. The picture stays the same. |
| Nút chính | Lưu file sạch | Save clean files |
| Trống | Chưa có SVG nào. Chọn file để bắt đầu. | No SVG files yet. Choose files to start. |
| Đạt | Hình không đổi | Picture unchanged |
| Không đạt | Giữ bản gốc vì hình bị lệch | Kept the original because the picture changed |
| File hỏng | Không đọc được file này. Thử xuất lại từ phần mềm vẽ. | Can't read this file. Try exporting it again. |
| Xong | Đã lưu {count} file | Files saved: {count} |

## 8. Tiêu chí hoàn thành
Dấu tích là đã thử bằng trình duyệt nối với phần xử lý thật. Chưa bấm thử trong app Windows.

- [x] Chọn 100 icon một lần, lưu được cả 100 và file gốc còn nguyên
- [x] Dán một đoạn mã SVG, thấy ngay hình trước và sau
- [x] File có mã script: danh sách "đã bỏ" ghi rõ, và file lưu ra không còn script
- [x] Icon đen một màu bật "Đổi màu theo chữ": đổi màu chữ trang web thì icon đổi theo
- [x] Dán mã React vào dự án React chạy được, không báo lỗi
- [x] 360 icon dùng để đo: không file nào đổi hình; mức Cân bằng giảm ít nhất 15% trên bộ MDI và Tabler
- [x] File hỏng không làm dừng các file còn lại
- [ ] Dùng được bằng bàn phím, ở nền sáng và nền tối, tiếng Việt và tiếng Anh

## 9. Công sức
Lớn. Làm theo thứ tự: bộ làm sạch và so hình → màn hình nhiều file → đổi màu, khung hình → sao chép mã.

## 10. Kết quả đo
360 icon, so hình theo quy tắc ở mục 5: không file nào đổi hình.

| Bộ icon | Cân bằng | Mạnh | SVGO 4.1.0 |
|---|---|---|---|
| MDI | 18,3% | 19,9% | 21,6% |
| Tabler | 17,4% | 18,3% | 17,7% |
| Bootstrap (đã nén sẵn) | 1,0% | 1,4% | 0,9% |

SVGO có 6 trong 360 file vượt mức lệch 0,1% của app.
