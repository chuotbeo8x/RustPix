# Tự cập nhật trong app

Trạng thái: **đã viết mã, chưa thử trên máy Windows và Mac thật**. Yêu cầu ngày 31/12/2026. Lý do và các cách khác: [nghiên cứu](https://claude.ai/artifact/F9TKPZUw7esHuLwscEdBxc).

## 1. Mục tiêu
Người đang dùng RustPix muốn lên bản mới ngay trong app, không phải vào GitHub tải file rồi giải nén, và không mất cài đặt.

## 2. Phạm vi
**Bản này có**
- Nút cập nhật trong **Cài đặt**, chạy trên Windows và macOS.
- Kiểm tra chữ ký của bản mới trước khi thay file.
- Trả lại bản cũ nếu thay file bị lỗi.
- Bỏ `config.json` khỏi file ZIP, để giải nén đè không làm mất cài đặt.

**Bản này chưa có**
- Tự kiểm tra khi mở app, tải sẵn trong nền, quay về bản cũ theo ý người dùng.
- Cập nhật bằng dòng lệnh.

## 3. Cách dùng
1. Mở **Cài đặt**, bấm **Kiểm tra phiên bản mới**.
2. Thấy "Đã có bản 0.4.0", dung lượng tải, nút **Cập nhật** và nút **Xem thay đổi** (mở trang phát hành).
3. Bấm **Cập nhật**: thấy thanh tiến độ và nút **Huỷ**.
4. Tải xong, app kiểm tra file, thay bản cũ rồi tự mở lại.
5. App mở lại và báo "Đã cập nhật lên bản 0.4.0".

## 4. Các tình huống khác
| Tình huống | Người dùng thấy |
|---|---|
| Đang dùng bản mới nhất | "Bạn đang dùng bản mới nhất" |
| Mất mạng, tải dở | Báo lỗi, nút **Thử lại**. App vẫn ở bản cũ |
| File sai chữ ký hoặc bị hỏng | "File tải về không an toàn nên đã bị xoá". App vẫn ở bản cũ |
| Đang nén ảnh hoặc lưu giấy tờ | Nút **Cập nhật** bị khoá, có ghi "Chờ xử lý ảnh xong" |
| Không ghi được vào thư mục app | Nêu lý do, nút **Mở trang tải** |
| App Mac đang chạy từ file DMG | "Hãy kéo RustPix vào Applications rồi thử lại" |
| Thay file bị lỗi giữa chừng | Trả lại bản cũ và báo lỗi |

## 5. Quy tắc
- Chỉ kết nối mạng khi người dùng bấm nút. Không gửi cài đặt hay ảnh.
- Chỉ nhận bản có số phiên bản cao hơn bản đang dùng.
- Mỗi lần phát hành có một file thông tin ghi số phiên bản và mã SHA-256 của từng file tải, và file này được ký. App kiểm tra chữ ký trước, rồi so mã của file tải về. Vì vậy không ai đưa được bản cũ có lỗi vào thay bản mới.
- Trên Windows chỉ thay `RustPix.exe`, giấy phép và hướng dẫn. Không đụng tới `config.json`, model AI, `RustPix_Output` hay file lạ trong thư mục.
- Trên macOS thay cả `RustPix.app`. Dữ liệu nằm ngoài app nên giữ nguyên.
- Bản cũ chỉ bị xoá sau khi bản mới đã mở được.

## 6. Thông tin cần lưu
- App không lưu thêm thông tin nào về người dùng.
- **Nhạy cảm:** khoá bí mật để ký bản cập nhật, nằm trong GitHub Secrets với tên `UPDATE_SIGNING_KEY`. Tạo bằng `node scripts/sign-update.mjs new-key <file>`. Chủ repo tự tạo và giữ một bản sao. Mất khoá thì các bản đã cài phải tải tay một lần để nhận khoá mới.

## 7. Chữ chính trên màn hình
- Nút: **Kiểm tra phiên bản mới**, **Cập nhật**, **Xem thay đổi**, **Huỷ**, **Thử lại**, **Mở trang tải**.
- Trạng thái: "Đang tải bản 0.4.0… 45%", "Đang kiểm tra file…", "Đang mở lại RustPix…".
- Có đủ tiếng Việt và tiếng Anh.

## 8. Tiêu chí hoàn thành
- [ ] Windows: bấm **Cập nhật**, app mở lại ở bản mới. Preset, thống kê và model AI còn nguyên.
- [ ] macOS: như trên, thử trên máy Mac thật. Ghi lại macOS có hỏi quyền hay không.
- [ ] Menu chuột phải trong Explorer vẫn chạy sau khi cập nhật.
- [ ] Ngắt mạng khi đang tải: app báo lỗi và vẫn dùng được.
- [ ] Sửa một byte trong file tải: app từ chối và xoá file.
- [ ] Giải nén ZIP mới đè lên thư mục cũ: cài đặt còn nguyên.
- [ ] Thiếu khoá ký thì việc phát hành dừng lại và báo rõ.
- [ ] `PRIVACY.md`, `SECURITY.md` và README đã nói về cập nhật trong app.

## 9. Công sức và giới hạn
- Công sức: vừa.
- Bản 0.3.0 chưa có phần này, nên người dùng phải tải tay thêm một lần.
- App không ký, nên phần mềm diệt virus hoặc macOS vẫn có thể chặn. Khi đó app hướng dẫn tải tay.
