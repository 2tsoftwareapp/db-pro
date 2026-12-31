# Bằng chứng

Ngày 2026-12-31, SQLite mẫu, cây làm việc trên `main` (HEAD `cc875bef`, chưa commit).

## Gate (cây cuối)

`cargo +nightly fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`cargo test --workspace --locked` (2155 qua, 0 lỗi), `tools/cc-scan.py crates/gpui-app/src --fail-on error`,
`cargo build --release --locked -p db-pro-gpui`: đều qua.

## Runtime

| Hạng mục | Cách kiểm | Kết quả |
|---|---|---|
| SQL editor, Explorer, Quick Open, Settings | bấm thử, dark, 1280×800 | đạt |
| Hộp thoại kết nối: URI, Enter để lưu | bấm thử, dark | đạt |
| Đổi driver PostgreSQL → SQLite để trống đường dẫn | bấm thử, light | đạt; các trường hợp còn lại do test |
| Welcome: mở kết nối đã lưu, không còn "UTF-8" | bấm thử, light | đạt |
| Khung app: status bar, nhãn bảng, icon rail | ảnh, dark, 1440×900 và 1920×1080 | đạt |
| Light mode: SQL, hộp thoại, Welcome, Settings | bấm thử, 1280×800 | không thấy lỗi |

| Light mode: SQL, bảng, lọc rỗng, transaction lỗi, Quick Open, hộp thoại, Welcome, Settings | ảnh, 1440×900 và 1920×1080 (đã xem 7 ảnh đại diện) | không thấy vỡ bố cục |
| PostgreSQL 18 cục bộ: dán URI, Test Connection | bấm thử | đạt |
| PostgreSQL: chạy hai câu, gạch chân tên sai, Apply Fix, lưới kết quả, cây cột | bấm thử, light | đạt |

Kết nối PostgreSQL dùng để chạy SQL được nạp sẵn vào dữ liệu thử (auth `trust`, không mật khẩu), vì
công cụ bấm thử không gõ vào ô mật khẩu. Đường lưu kết nối PostgreSQL có mật khẩu chưa được kiểm.

## Chưa kiểm

Lưu kết nối PostgreSQL có mật khẩu; transaction trên PostgreSQL; tiến độ export trên status bar; trạng
thái loading.

## Bốn lỗi P2 (2026-12-31, chưa commit)

Gate trên cây cuối: fmt, clippy, test (2164 qua, 0 hỏng) đạt; cc-scan và build release đạt trước khi
sửa một fixture trong `runtime` (chỉ file test). Fixture huỷ Test Connection gửi mật khẩu trống nên
được đổi sang mật khẩu giả.

Bấm thử (light, 1280×800, PostgreSQL 18 `trust` cục bộ):

- Password để trống → Test báo đúng lỗi trong hộp thoại, không toast.
- SQLite đường dẫn không tồn tại → Save bị chặn, không lưu gì; bật "Create … if missing" → lưu được.
- Kết nối `auth:none` nạp sẵn → kết nối lại và chạy SQL được.
- Transaction lỗi → chỉ còn một "Review rollback" ở banner, Commit bị khoá.

Bấm thử bổ sung bằng điều khiển toàn màn hình (dark, data dir trống, cùng server):

- New connection → PostgreSQL → Auth method "No password": ô Password và "Save password" ẩn.
- Test Connection → "Connection succeeded" trong hộp thoại, không toast, nút Save không bị che.
- Save → lưu được; bấm hồ sơ ở Welcome → Connected, explorer hiện `customers` và `orders`.

Chỉ có test, chưa bấm: SQLite file có sẵn; rollback khi mất session.
