# Kết quả điều tra

Baseline: `8823bf3172fd4e869342ced7e6db6a7db8773bbd`.

- P2: lệnh Cargo thông thường bị `RUSTUP_TOOLCHAIN=1.96.1` ghi đè dù
  `rust-toolchain.toml` pin `1.100.1`; workspace yêu cầu Rust `1.100`.
  Makefile dùng explicit toolchain, không sửa môi trường global.
- P2: đường dẫn `./target/release/db-pro-native` không tồn tại trên máy này;
  `cargo metadata` báo `/data/cargo-target`. `make run` và `make run-release` gọi `cargo run`
  để Cargo tự tìm executable theo cấu hình output.
- README còn ghi pin `1.95.0`; thay bằng tham chiếu file pin để tránh lệch phiên bản.

Đây là lỗi quy trình build local; không có bằng chứng lỗi compiler hoặc app.
Không đổi pipeline phát hành và không suy ra release qualification từ build local.
