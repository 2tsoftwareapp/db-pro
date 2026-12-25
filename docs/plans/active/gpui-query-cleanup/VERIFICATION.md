# Verification

Baseline: `main` @ 379a7c6, clippy sạch, 238 test của `db-pro-gpui` pass.

| Lệnh | Kết quả |
|---|---|
| `cargo +nightly fmt --all -- --check` | sạch |
| `cargo clippy --workspace --all-targets -- -D warnings` | sạch |
| `cargo test -p db-pro-gpui` | 243 pass, 0 fail |
| `cargo test --workspace --no-fail-fast` | 1364 pass, 1 fail, 105 ignored |
| `python3 tools/cc-scan.py . --fail-on error` | pass, sau khi mang commit `cda44f6` của PR #664 sang (`main` đang fail 3 lỗi) |

Test fail là `delete_secret_reports_a_store_that_could_not_delete` trong `db-pro-infrastructure`, crate không bị sửa.
Test dựa vào thư mục chỉ đọc, mà môi trường chạy bằng root nên vẫn ghi được.

Lần chạy cả workspace diễn ra trước chỉnh sửa cuối (`is_zoom_in`); sau đó chạy lại fmt, clippy và test của `db-pro-gpui`.

Ảnh chụp trước và sau trên Linux (Xvfb, SQLite mẫu, dark, 1280x870) giống nhau từng pixel ở 5 trạng thái:
`query`, `table_preview`, `table_preview_record`, `table_tabs`, `table_preview_editing`.

Chưa kiểm tra: light mode, 1440x900, 1920x1080, và thao tác tay (menu tab, menu "More query actions", sửa ô ở Record view).
