# Chuẩn hóa build local

Trạng thái: `COMPLETED`.

Mục tiêu: build/chạy `db-pro-native` theo `rust-toolchain.toml`, kể cả khi
`RUSTUP_TOOLCHAIN` ghi đè compiler hoặc Cargo dùng output directory riêng.

Phạm vi: Makefile dùng GNU Make/POSIX shell, các lệnh Cargo trực tiếp
và hướng dẫn README. Làm trực tiếp trên `main` theo yêu cầu chủ repo.
Không sửa compiler pin, Cargo config của máy, CI release, UI hoặc database.

Tiêu chí: setup không đổi default toolchain; build giữ `--locked`; run chỉ mở
app qua `cargo run` sau build thành công; hỗ trợ dev/release và tham số app;
doctor báo compiler và target directory; test các lỗi vừa gặp và build release thật.
