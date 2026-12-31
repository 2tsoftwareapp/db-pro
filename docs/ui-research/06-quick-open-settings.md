# Màn 6: Quick Open và Settings

Ngày 2026-12-31. Ảnh chụp trước commit `acb7a713`; phần code đã đối chiếu với working tree hiện tại.

## 1. Tham chiếu

- [Search Everywhere](https://www.jetbrains.com/help/idea/searching-everywhere.html): mở ra là danh sách tệp gần đây.
- [VS Code Quick Picks](https://code.visualstudio.com/api/ux-guidelines/quick-picks): chọn từ danh sách lọc được.
- [Windows app settings](https://learn.microsoft.com/en-us/windows/apps/design/app-settings/guidelines-for-app-settings):
  thay đổi có hiệu lực ngay, không đòi nút xác nhận.

## 2. Quy chuẩn (đánh giá thiết kế của báo cáo)

1. Mỗi kết quả một dòng để thấy được nhiều.
2. Không lặp lại thông tin của dòng đang chọn.
3. Thấy được vì sao một kết quả khớp.
4. Nút trong Settings phải làm đúng tên của nó.

## 3. db-pro so với quy chuẩn

**Đang tốt:** tìm mờ có xếp hạng; phạm vi chuyển bằng Tab; `>` sang lệnh; Settings có ô tìm và cây mục rõ.

| # | Hạng mục | Kết quả | Bằng chứng |
|---|---|---|---|
| 1 | Cancel trong Settings | **Chưa đạt** | Công tắc và nút chọn lưu ngay (`save_settings`); Cancel chỉ đặt lại ô nhập chữ (`reset_pending_inputs`) |
| 2 | Mật độ Quick Open | **Chưa đạt** | Hai dòng mỗi kết quả, thấy khoảng 8 |
| 3 | Lặp thông tin | **Chưa đạt** | Dải xem trước lặp dòng đang chọn; chân lặp "↵ Open" |
| 4 | Tô chỗ khớp | **Chưa đạt** | `palette_entry_to_item` vẽ tiêu đề trơn |

## 4. Thứ tự sửa

1. Settings: không có ô nhập chờ lưu thì chân trang chỉ có "Done"; đang có thì "Discard" và "Apply".
2. Quick Open mỗi kết quả một dòng.
3. Bỏ dải xem trước và chữ "↵ Open" lặp.
4. Tô phần khớp trong tiêu đề.

Để sau: mục gần đây khi ô tìm trống.

## 5. Chưa kiểm

Schema lớn, light mode, các trang Settings khác ngoài Database General, bàn phím cuộn danh sách.
