# Checklist

- [x] Tái hiện lỗi catalog bằng truy vấn chỉ đọc trên Oracle đã lưu.
- [x] Sửa nguồn identity/virtual metadata, giữ tập cột đang hiển thị.
- [x] Gom parse/tên provider trong DriverType, bỏ match provider trong view.
- [x] Test core 609/609; connection 86/86; export/snippet 19/19.
- [x] Oracle live: identity/virtual, PK/index/check metadata, fetch qua 100 dòng.
- [x] Kết nối Oracle đã lưu: introspection và TableDataApi preview thực tế, chỉ đọc.
- [x] PostgreSQL live introspection; SQLite kết nối và introspection trong native captures.
- [x] Release capture build, format, workspace check, backend Clippy và UI architecture.
- [x] Kiểm tra ảnh light/dark, ba kích thước, normal/hover và dialog loading/error.
- [x] Oracle native UI end-to-end: auto-connect → chọn bảng → 15 dòng hiển thị đúng; light/dark ở cả ba kích thước.
- [x] Test hồi quy vị trí row: RED trước sửa, GREEN sau sửa; 12 tổ hợp theme/viewport/độ rộng cột.
- [ ] Full workspace tests/lint: còn lỗi nền ngoài phạm vi, xem VERIFICATION.md.
