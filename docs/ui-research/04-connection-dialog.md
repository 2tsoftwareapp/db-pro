# Màn 4: Hộp thoại kết nối

Ngày 2026-12-31. Ảnh dùng để chấm chụp lúc 01:04, ngay trước commit `acb7a713` (01:09), vì màn hình
máy đang khoá nên chưa chụp lại được. Mọi mục "Chưa đạt" đều đã đối chiếu với code hiện tại.

## 1. Tham chiếu

Theo tài liệu [DataGrip Data Sources](https://www.jetbrains.com/help/datagrip/data-sources-and-drivers-dialog.html):
dán URL thì các trường được điền từ URL, và có Test Connection ngay dưới phần thông tin kết nối để
kiểm trước khi bấm OK. Lần research này không tìm được tài liệu tương đương cho DBeaver và DBX, nên
phần quy chuẩn dưới đây chủ yếu là đánh giá thiết kế của báo cáo.

## 2. Quy chuẩn dùng để chấm

1. Tiêu đề nói rõ đang tạo mới hay đang sửa kết nối nào.
2. Gợi ý trong ô nhập phải đúng với ngữ cảnh và không bị cắt.
3. Enter trong ô nhập một dòng chạy nút chính.
4. Điều khiển chỉ có hình (chấm màu) phải có tên khi rê chuột và cho trình đọc màn hình.
5. Không dùng nhãn phụ không thêm thông tin.

## 3. db-pro so với quy chuẩn

**Đang tốt:** dán URI điền trường; Test Connection có huỷ; báo lỗi có "Review Host" và "Retry Test";
hỏi trước khi bỏ thay đổi; Esc, Cmd+S; kiểm trường bắt buộc khi lưu; tìm và lọc driver.

| # | Hạng mục | Kết quả | Bằng chứng |
|---|---|---|---|
| 1 | Tiêu đề | **Chưa đạt** | Luôn là "Data Sources · 7 drivers" (`connection_editor_view.rs`) |
| 2 | Gợi ý mật khẩu | **Chưa đạt** | Kết nối mới vẫn ghi "Blank keeps the saved password", và chữ bị cắt (`connection_editor.rs`, `placeholder`) |
| 3 | Enter | **Chưa đạt** | Không nơi nào trong `app/` xử lý `InputEvent::PressEnter` |
| 4 | Chấm màu | **Chưa đạt** | Bảy chấm không có nhãn, chấm đầu không rõ nghĩa là "không màu" |
| 5 | Nhãn thừa | **Một phần** | "Safe guard" cạnh "Read-only mode" |

## 4. Thứ tự sửa

1. Gợi ý mật khẩu theo ngữ cảnh: mới thì "Password", đang sửa thì "Unchanged if blank".
2. Enter trong ô một dòng làm đúng việc của Cmd+S.
3. Tiêu đề "New connection" hoặc "Edit <tên>".
4. Tooltip và nhãn trợ năng cho chấm màu.
5. Bỏ "Safe guard".

## 5. Chưa kiểm

Ảnh bản hiện tại, tab SSH/SSL và Options, thử kết nối PostgreSQL thật, điều hướng bằng Tab.
