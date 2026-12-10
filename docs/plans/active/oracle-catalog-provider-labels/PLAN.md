# Oracle catalog và nhãn provider

Trạng thái: RUNTIME_VERIFY. Baseline: `8823bf3172fd4e869342ced7e6db6a7db8773bbd`.

Sửa lỗi mở bảng Oracle và badge sai provider trên native app, và vị trí dòng dữ liệu trong result grid. Giữ danh sách cột từ `ALL_TAB_COLUMNS`; lấy cờ identity/virtual từ `ALL_TAB_COLS`. Gom parse tên, tên hiển thị và tên rút gọn provider vào `DriverType`, dùng chung cho runtime, mapper, explorer và topbar. Không thay đổi giao dịch, thông tin kết nối đã lưu hoặc clipboard/build đang sửa trước đó.

Tiêu chí: introspection và xem bảng Oracle thành công; identity/virtual metadata đúng; badge đúng cho mọi provider hiện có và không giả mạo provider chưa biết. Test mục tiêu, release build và ảnh light/dark phải được ghi trong VERIFICATION.md. PostgreSQL/SQLite được kiểm tra độc lập khi có fixture.
