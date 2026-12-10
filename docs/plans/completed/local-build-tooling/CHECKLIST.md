# Kiểm tra

- [x] Đọc pin từ `rust-toolchain.toml`, chọn compiler bằng `cargo +<pin>`.
- [x] `setup` cài pin và components, không gọi `rustup default`.
- [x] `doctor` báo compiler, biến ghi đè và Cargo target directory.
- [x] Build dev/release với lockfile; `cargo run` tự tìm executable.
- [x] Run từ repo (hoặc `make -C`), truyền tham số app bằng `ARGS`.
- [x] Build thất bại không chạy executable cũ.
- [x] README dùng Makefile thay đường dẫn binary giả định.
- [x] `make` mặc định hiện help; `make help` liệt kê target từ mô tả trong Makefile.
- [x] 5 kiểm tra tự động bằng Cargo giả lập và build release thật thành công.
- [x] PostgreSQL/SQLite: n/a, không thay hành vi database.
- [x] UI runtime: n/a, không sửa UI; chưa mở cửa sổ app trong tác vụ này.
