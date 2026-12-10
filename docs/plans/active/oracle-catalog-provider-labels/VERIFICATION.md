# Verification

Baseline: `8823bf3172fd4e869342ced7e6db6a7db8773bbd`; bản sửa chưa commit, source blob SHA và SHA-256 binary nằm trong `/home/vietis/.agents/outputs/db-pro/testresults/oracle-provider-fix/source-manifest.json`.

| Kiểm tra thực thi | Kết quả |
|---|---|
| Probe baseline chỉ đọc trên Oracle đã lưu | Oracle 26ai 23.26.3; FAIL ORA-00904 C.VIRTUAL_COLUMN |
| Probe sau sửa, runtime ConnectionApi → SchemaApi → TableDataApi | PASS: 588 bảng, 29.025 cột; preview 15 dòng/41 cột, tổng 15 dòng; 3,41 giây |
| `cargo +1.100.1 test --locked -p db-pro-core` | 609 passed, 0 failed; doctest 0 |
| `cargo +1.100.1 test --locked -p db-pro-app connection` | 86 passed, 0 failed |
| `cargo +1.100.1 test --locked -p db-pro-app result_grid_export` | 19 passed, 0 failed |
| `cargo +1.100.1 test --locked -p db-pro-infrastructure --test oracle_live -- --ignored` | 1 passed, 0 failed; cô lập Oracle 26ai tại localhost:15229; kiểm chứng identity/virtual mới, metadata cột C150 và query 250 dòng |
| Cùng Oracle live test trước/sau bỏ SQL paging catalog | 92,71 s / 13,38 s; một lần mỗi bản, không phải benchmark thống kê |
| `cargo +1.100.1 test --locked -p db-pro-infrastructure --test pg_integration pg_introspect_tables -- --ignored` | 1 passed, 0 failed; PostgreSQL 18 cô lập, localhost:15439, fixture schema/seed của repo; lượt đầu thiếu fixture đã fail rồi nạp fixture và chạy lại |
| SQLite native runtime | Kết nối fixture thành công, schema 11 bảng/2 views/1 trigger; ảnh normal light/dark |
| `cargo +nightly fmt --all -- --check` | PASS |
| `cargo +1.100.1 check --locked --workspace` | PASS; cảnh báo unused import GPUI có sẵn |
| `cargo +1.100.1 clippy --locked -p db-pro-core -p db-pro-infrastructure -p db-pro-runtime --all-targets -- -D warnings` | PASS |
| `cargo +1.100.1 build --release --locked -p db-pro-native --features capture` | PASS; binary `/data/cargo-target/release/db-pro-native` |
| `bash scripts/check-ui-architecture.sh` | PASS |
| `python3 tools/cc-scan.py <8 source paths sửa>` | Không có error; 2 cảnh báo nền ở shell_topbar_view.rs (line width/long function), không sửa |
| `git diff --check` | PASS |

## Gate chưa xanh

- `cargo +1.100.1 test --locked --workspace`: lượt đầu fail linker thiếu tên thư viện `libxkbcommon-x11.so`. Thư viện runtime `.so.0` đã có; dùng symlink tạm ngoài repo và `LIBRARY_PATH=/tmp/dbpro-oracle-link` để chạy lại. db-pro-app: 826 passed / 1 failed (`shell_tasks_stream_and_cancel_579`, exit 2 thay vì 0); lệnh dừng trước các package sau. Lỗi cùng nội dung đã được ghi trước ở plan GPUI, không thay đổi source liên quan trong patch này.
- Workspace Clippy `-D warnings`: FAIL tại metadata_text/ui.rs:81 (`manual_div_ceil`), source baseline không đổi. Không thêm allow vào source. Một lượt scoped lint có tham số allow bị dừng (143), không tính pass; backend Clippy không suppress đã pass riêng.
- Full perf scan: dừng theo timeout 60 s, không có kết quả đầy đủ. Scan `db` riêng: WARN vì script yêu cầu kết nối live; không tính pass. Probe/live test ở trên là bằng chứng runtime thực tế.
- Đã xác minh native UI Oracle auto-connect → mở bảng → dữ liệu hiển thị, xem bổ sung bên dưới. Không đánh dấu COMPLETED vì các quality gate toàn workspace chưa xanh.

## Ảnh

`/home/vietis/.agents/outputs/db-pro/artifacts/oracle-provider-fix/`: 24 PNG (1280×800, 1440×900, 1920×1080 × light/dark × normal/hover/loading/error). Đã kiểm tra ảnh render, badge ORA/PG/SQLITE, hover, active SQLite và trạng thái dialog. Loading là dialog Oracle test pending; error là validation dialog, không phải lỗi từ server. Ảnh loading ban đầu đã settle về normal nên đã chụp lại bằng fixture pending.

Nhóm `providers-*` là fixture native đã ẩn thông tin kết nối. Nhóm `oracle-live-table-*` bổ sung bên dưới là dữ liệu Oracle live. Capture đầu dùng kho persistence UI mặc định; các lượt sau cách ly XDG_DATA_HOME/XDG_CONFIG_HOME. Không sửa metadata/credential của kết nối gốc; đã kiểm tra không có placeholder DEMO lưu trong persistence UI gốc. Log và source manifest: `/home/vietis/.agents/outputs/db-pro/testresults/oracle-provider-fix/`.

## Bổ sung: native Oracle UI và vị trí row

- `cargo +1.100.1 test --locked -p db-pro-app data_rows_start_directly_below_the_header_and_inside_the_viewport` trước sửa: 0 passed / 1 failed. Header chiếm chiều cao làm row đầu nằm dưới viewport.
- Sau thêm `.auto_shrink([false, true])` cho header ScrollArea: `cargo +1.100.1 test --locked -p db-pro-app result_grid_body_view` → 4 passed / 0 failed. Test mới kiểm tra 12 tổ hợp (light/dark × 3 kích thước × narrow/wide), mỗi tổ hợp qua 3 frame.
- Native UI dùng bản release mới và clone local của cấu hình/secret đã lưu; không sửa DB gốc: auto-connect Oracle thành công, introspection 588 bảng, mở AP_BATCHES_ALL bằng pointer thật trên X11 ảo; hiển thị 15 dòng ngay dưới header và 41 cột. Xác minh cả light/dark tại 1280×800, 1440×900, 1920×1080. Đã kiểm tra 6 PNG cuối bằng ảnh render; OCR/assertion chỉ phụ trợ. Một lượt OCR full-image ở 1920 không bắt được footer, đã chuyển sang kiểm tra vùng data và chạy lại thành công.
- 6 ảnh `oracle-live-table-<size>-<theme>.png` là bằng chứng cuối. Hai ảnh có hậu tố `before-grid-fix` ghi lại lỗi blank grid trước sửa. Tổng thư mục hiện có 24 fixture PNG + 6 live PNG + 2 before PNG.
- `cargo +1.100.1 build --release --locked -p db-pro-native` sau cùng: PASS, binary mặc định không cần feature capture; source/binary manifest đã làm mới.
- App Clippy với exception CLI cho manual_div_ceil vẫn FAIL vì 2 `obfuscated_if_else` có sẵn tại agent_actions.rs:61/64 (source baseline không đổi). Không thêm allow vào source và không sửa lỗi ngoài scope.
- Workspace suite 826/1 nêu trên chạy trước bản sửa một dòng header; không chạy lại toàn suite đã biết có lỗi nền. Test render liên quan, fmt, UI architecture, release build đã chạy lại sau sửa.
