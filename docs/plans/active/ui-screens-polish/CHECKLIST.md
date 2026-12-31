# Task và tiêu chí hoàn thành

## Chung cho mọi task

- [x] fmt, clippy `-D warnings`, `cargo test --workspace`, cc-scan, release build đều qua.
- [ ] Diff không bỏ hay đổi hành vi nào ngoài task.
- [ ] Bấm thử trên app thật; chụp dark và light ở 1280×800, 1440×900, 1920×1080. Còn thiếu: xem VERIFICATION.

## Theo task

| Task | Hoàn thành khi |
|---|---|
| SQL editor, kết quả | Tên bảng sai được gạch chân; Apply Fix sửa đúng; lưới giống lưới bảng; tab mang tên bảng |
| Explorer | Bấm tên chỉ chọn, mũi tên mới bung; lọc rỗng có Clear filter chạy được |
| Hộp thoại kết nối | Enter ở URI điền trường; Enter ở trường khác lưu; tiêu đề đúng New/Edit |
| Welcome | Kết nối đã lưu hiện ở giữa, không lộ thông tin đăng nhập; bấm vào thì mở |
| Quick Open, Settings | Tô đậm phần khớp; nhập dở thì có Apply/Discard; số ngoài khoảng bị báo lỗi |
| Khung app | Status bar không còn số liệu query và "UTF-8"; tiến độ export, nhãn bảng/ER/history vẫn còn; icon Test Check khác Tasks |
| Đổi driver | Dán URI PostgreSQL rồi chọn SQLite/DuckDB thì ô đường dẫn trống; đổi giữa các driver server vẫn giữ database; sửa kết nối đã lưu không mất dữ liệu khi chỉ mở ra |

## Bốn lỗi P2 (định nghĩa hoàn thành)

- [x] Rollback: khi transaction lỗi, chỉ banner có "Review rollback"; toolbar còn Commit bị khoá. Mất session thì vẫn có lối rollback như cũ.
- [x] SQLite: Save/Test với file không tồn tại và không bật "Create … if missing" báo lỗi trong hộp thoại; `:memory:`, `file:` URI, file có sẵn, hoặc bật tạo file thì không đổi.
- [x] PostgreSQL trust: chọn "No password" thì Test và Save đạt, kết nối lại được. Chọn "Password" mà để trống thì Test báo đúng lỗi như Save. Sửa kết nối có mật khẩu đã lưu mà để trống ô thì vẫn dùng mật khẩu cũ.
- [x] Toast: Test đạt/lỗi và Save lỗi khi hộp thoại đang mở không hiện toast (vẫn ghi vào chuông, banner trong hộp thoại giữ nguyên).
- [x] Gate fmt, clippy, test, cc-scan, build đạt trên cây cuối.
