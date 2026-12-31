# Màn 5: Welcome

Ngày 2026-12-31. Ảnh chụp trước commit `acb7a713` (màn hình máy đang khoá); phần code đã đối chiếu
với working tree hiện tại.

## 1. Tham chiếu

[TablePlus](https://docs.tableplus.com/gui-tools/manage-connections): màn chào là danh sách kết nối
đã lưu, mở bằng một thao tác, có nhóm. Không tìm được tài liệu về danh sách kết nối trên màn chào của
DataGrip, và không tìm được tài liệu màn chào của DBX.

## 2. Quy chuẩn (đánh giá thiết kế của báo cáo)

1. Người đã có kết nối thấy và mở được chúng ngay ở vùng chính.
2. Chữ trên màn hình phải đúng sự thật.
3. Tên bị cắt phải xem được đầy đủ.
4. Một lệnh không lặp lại trong cùng một vùng.

## 3. db-pro so với quy chuẩn

**Đang tốt:** dán URL kết nối nhanh; thẻ driver mở sẵn đúng loại; phím tắt hiện cạnh lệnh; xoá kết
nối có xác nhận.

| # | Hạng mục | Kết quả | Bằng chứng |
|---|---|---|---|
| 1 | Kết nối đã lưu | **Chưa đạt** | Vùng chính chỉ có hộp viền đứt "2 saved", còn thẻ driver chiếm phần lớn |
| 2 | Chữ đúng | **Chưa đạt** | Hộp đó ghi "Saved connections appear here" nhưng không liệt kê (`render_saved_connections_summary`) |
| 3 | Tên bị cắt | **Chưa đạt** | Sidebar hiện hai dòng "Capture Sample…" giống hệt nhau, không có tooltip |
| 4 | Lệnh lặp | **Một phần** | "New Data Source" ở header và "Create new connection" ở Quick actions, cùng ⌘N |

## 4. Thứ tự sửa

1. Vùng chính liệt kê kết nối đã lưu (tên, driver, đích), bấm là mở; đặt trên phần driver.
2. Bỏ câu "Saved connections appear here" và hộp đếm.
3. Tooltip tên đầy đủ và đích cho dòng kết nối ở sidebar.
4. Bỏ "Create new connection" khỏi Quick actions.

## 5. Chưa kiểm

Lần chạy đầu không có kết nối nào, danh sách rất dài, cửa sổ hẹp, light mode.
