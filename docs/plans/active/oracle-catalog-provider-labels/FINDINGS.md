# Findings

Baseline: `8823bf3172fd4e869342ced7e6db6a7db8773bbd`.

- P1: `crates/infrastructure/src/oracle/schema.rs` truy vấn `C.VIRTUAL_COLUMN` từ `ALL_TAB_COLUMNS`; probe chỉ đọc trên kết nối đã lưu, Oracle 26ai 23.26.3, trả ORA-00904. `ALL_TAB_COLS` có cờ này; `ALL_TAB_COLUMNS` giữ đúng tập cột đang hiển thị.
- P2: `crates/app/src/explorer/explorer_connection_row_view.rs` gán mọi provider khác PostgreSQL thành SQLITE; topbar cũng chỉ phân biệt PostgreSQL/SQLite.
- P2: `driver_type_from_name` thiếu Oracle khiến nhánh FETCH FIRST của snippet không thể chạy. Dùng chung parser `DriverType` để tránh bảng nhận diện bị lệch giữa các lớp.
- Đã bác bỏ giả thuyết lỗi bind limit/offset: oracle-rs bind theo vị trí xuất hiện; không đổi pagination.

Nguồn đối chiếu catalog: https://docs.oracle.com/en/database/oracle/oracle-database/19/refrn/ALL_TAB_COLS.html và https://docs.oracle.com/en/database/oracle/oracle-database/19/refrn/ALL_TAB_COLUMNS.html.

- Runtime: catalog SQL paging 100 dòng là workaround cho driver cũ; driver hiện hỗ trợ fetch cursor. Bỏ việc chạy lại toàn bộ catalog theo từng page, dùng cursor với `PRODUCT_MAX_ROWS + 1` và báo lỗi nếu vượt giới hạn. Kết nối người dùng trả 588 bảng/29.025 cột và preview 15 dòng/41 cột; tổng probe 3,41 giây.
- Gate nền: workspace test fail ở `shell_tasks_stream_and_cancel_579`, cùng lỗi đã ghi tại `docs/plans/active/gpui-kit-migration/VERIFICATION.md:620`; source test/executor không đổi. Clippy fail `manual_div_ceil` tại `crates/ui/src/components/metadata_text/ui.rs:81`, dòng này tồn tại ở baseline.

- P1 đã sửa, xác minh UI: `crates/app/src/result_grid/result_grid_body_view.rs` ở baseline `8823bf3172fd4e869342ced7e6db6a7db8773bbd` dùng horizontal header ScrollArea với auto_shrink mặc định [false, false]. Header chiếm toàn chiều cao, đẩy 15 dòng xuống sát đáy và khuất viewport. Bản sửa chỉ bật co theo chiều dọc ở header; không đổi chiều rộng hoặc body virtualization. Test geometry mới fail trước sửa (0/1) và pass sau sửa (4/4 cả module).
- Native UI cuối: auto-connect Oracle → UiCommand/runtime → introspection 588 bảng → chọn AP_BATCHES_ALL → hiện đủ 15 dòng/41 cột; ảnh cả 3 kích thước, light/dark. Chỉ thực hiện thao tác đọc/chuyển theme.
