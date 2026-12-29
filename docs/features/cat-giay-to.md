# Cắt giấy tờ

Trạng thái: **đã làm xong, chờ dùng thử với giấy tờ thật**. Yêu cầu ngày 29/12/2026.

## 1. Mục tiêu
Người dùng chụp CCCD, hộ chiếu, bằng lái, thẻ ngân hàng hoặc giấy A4 bằng điện thoại. Họ muốn lấy riêng tờ giấy, thẳng và rõ như bản quét, mà ảnh không rời khỏi máy.

## 2. Cách dùng
1. Mở **Công cụ** → **Giấy tờ**.
2. Kéo ảnh vào, hoặc bấm **Chọn ảnh** / **Chọn thư mục**.
3. Ảnh **Sẵn sàng** là đã tìm được viền. Ảnh **Cần chỉnh góc** có ghi lý do: kéo bốn góc vào mép giấy rồi bấm **Xác nhận vùng cắt**.
4. Chỉnh màu, độ sáng nếu cần. Chọn JPG, PNG hoặc PDF.
5. Bấm **Lưu tất cả** hoặc **Lưu ảnh này**. File mới nằm trong `RustPix_Crop` cạnh ảnh gốc, hoặc thư mục bạn chọn.

Bốn góc cũng chỉnh được bằng phím mũi tên (giữ Shift để đi nhanh). Ảnh có nhiều giấy tờ thì bấm vào tờ cần cắt, hoặc bấm **Tách từng giấy tờ**.

Khi lưu PDF, **Xếp lên giấy A4 để in** đang bật sẵn: thẻ đúng cỡ thật (8,56 × 5,4 cm), tối đa 4 thẻ xếp dọc hoặc 8 thẻ thành hai cột một trang, theo thứ tự trong danh sách. Hai mặt CCCD nằm trên dưới. Giấy khác mỗi tờ một trang A4. Khi in chọn cỡ 100%.

## 3. Quy tắc
- Chỉ ảnh **Sẵn sàng** được lưu. Ảnh chưa chắc chắn không bao giờ tự cắt.
- Không ghi đè ảnh gốc hay file đã có: tên trùng thì thêm `-2`, `-3`.
- Mặc định giữ màu gốc và cỡ ảnh lớn nhất mà ảnh chụp có.
- Mỗi lần chỉ xử lý một ảnh lớn. Bộ nhớ của phần tìm viền được trả lại khi xong danh sách.

## 4. Cách tìm viền
1. Thu nhỏ ảnh, làm mờ nhẹ, tìm cạnh ở nhiều mức và nhiều kênh màu.
2. Lấy các hình bốn cạnh từ đường bao, đường thẳng và mảng sáng tối.
3. Chấm điểm từng hình: cạnh có liền không, hai bên cạnh có khác màu đều không, hình có lồi không, tỷ lệ có giống giấy tờ không, bên trong có chữ không.
4. Loại điện thoại, màn hình, mặt bàn trống. Hai viền gần như rõ ngang nhau thì hỏi lại.
5. Đẩy bốn cạnh vào đúng mép trên ảnh lớn hơn, rồi đoán chiều chữ để tự xoay.

## 5. Kết quả kiểm tra ngày 29/12/2026
- 380 ảnh dựng bằng máy, tạo sau khi đã chỉnh xong phần chấm điểm (nửa đầu còn giúp thêm hai quy tắc nhỏ, nửa sau thì không). Trong đó 296 ảnh có một giấy tờ nằm trọn trong ảnh: 241 ảnh tự cắt đúng, 0 ảnh tự cắt sai, 55 ảnh cần xem lại hoặc chỉnh tay. 84 ảnh còn lại (nhiều tờ, bị cụt, không có giấy tờ): không ảnh nào tự cắt.
- Góc lệch khoảng 0,09% đường chéo ảnh (dưới 2 điểm ảnh trên ảnh 1200×900).
- 10 ảnh chụp thật (chủ yếu là trang giấy và biểu mẫu): 9 ảnh tự nhận đúng, 1 ảnh hỏi lại.

## 6. Giới hạn đã biết
- Chưa thử với ảnh CCCD, hộ chiếu, thẻ thật, vì không có ảnh mẫu.
- Trang A4 kín chữ chụp ngược thường không tự xoay được: bấm **Xoay 90°**.
- Hộ chiếu có cùng tỷ lệ với A4 nên khi in sẽ phóng ra cả trang A4, không đúng cỡ thật.
- Giấy trắng trên nền trắng, hoặc bị che mất góc, thường phải chỉnh tay.
