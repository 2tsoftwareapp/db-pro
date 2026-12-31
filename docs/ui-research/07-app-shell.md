# Màn 7: Khung app (thanh tiêu đề, rail trái, status bar)

Ngày 2026-12-31. Ảnh chụp từ release build của working tree hiện tại, SQLite mẫu, 1280×800.

## 1. Tham chiếu

- [VS Code status bar](https://code.visualstudio.com/api/ux-guidelines/status-bar): nhãn ngắn, mục toàn
  workspace bên trái, mục theo ngữ cảnh bên phải.
- [VS Code activity bar](https://code.visualstudio.com/api/ux-guidelines/activity-bar): tên rõ, không
  dùng lại icon đã có.
- [IntelliJ status bar](https://www.jetbrains.com/help/idea/status-bar.html): widget encoding cho biết
  và cho đổi encoding của tệp đang xem.

## 2. Quy chuẩn (đánh giá thiết kế của báo cáo)

1. Status bar chỉ hiện thứ thay đổi được hoặc bấm được.
2. Một số liệu chỉ viết một kiểu trên cùng màn hình.
3. Mỗi mục trên rail có hình phân biệt được.

## 3. db-pro so với quy chuẩn

**Đang tốt:** trạng thái kết nối và transaction rõ; tooltip kèm phím tắt trên rail; ⌘P giữa thanh tiêu
đề; nút bật tắt panel ở góc.

| # | Hạng mục | Kết quả | Bằng chứng |
|---|---|---|---|
| 1 | Số liệu query | **Chưa đạt** | Status bar ghi "0 ms · 6 rows", tab kết quả ghi "6 rows · <1 ms" (`runtime_events.rs`, `format_single_query_summary`) |
| 2 | Mục cố định | **Chưa đạt** | "UTF-8" là chuỗi cố định, không bấm được (`status_bar.rs`) |
| 3 | Icon rail | **Chưa đạt** | Tasks (`ListTodo`) và Test Check (`ListChecks`) nhìn gần như nhau (`activity_rail_model.rs`) |
| 4 | Tên kết nối | **Một phần** | Hiện ở thanh tiêu đề, thẻ trong Explorer và status bar |

## 4. Thứ tự sửa

1. Bỏ số liệu query khỏi status bar; tab kết quả và nhãn cạnh câu lệnh đã có.
2. Bỏ "UTF-8".
3. Đổi icon Test Check sang hình khác hẳn.

Mục 4 giữ nguyên: thẻ trong Explorer và nút trên thanh tiêu đề là hai chỗ chuyển kết nối, bỏ chỗ nào
là quyết định sản phẩm.

## 5. Chưa kiểm

Light mode, 1920×1080, rail khi cửa sổ thấp, trạng thái MongoDB.
