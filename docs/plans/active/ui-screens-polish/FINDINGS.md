# Phát hiện khi kiểm

Đã sửa:

- P2: đổi driver server → file giữ tên database làm đường dẫn file.
- Status bar Welcome còn "UTF-8" dù worker báo không có.
- Lượt sửa khung app bỏ luôn tiến độ export và nhãn màn con ở status bar; đã trả về và sửa lại.

Còn mở:

- P2: khi transaction lỗi, "Review rollback" hiện ở cả toolbar và khung cảnh báo.
- P2: kết nối SQLite lưu được với đường dẫn không tồn tại mà không chạy Test.
- P2 (có sẵn trong `core`): Test Connection đạt khi để trống mật khẩu, nhưng Save từ chối với
  "authentication failed: database password is required". Server dùng `trust` không lưu được từ form.
- P2: thông báo "Connection test passed" che nút Save của hộp thoại ở 1280×800 cho tới khi tự tắt.

P0/P1: không thấy trong phạm vi đã kiểm.

## Đã sửa 2026-12-31

Bốn lỗi P2 ở trên (rollback trùng, SQLite path, PostgreSQL không mật khẩu, toast che Save). Bằng chứng và phần chưa bấm: VERIFICATION.md.
