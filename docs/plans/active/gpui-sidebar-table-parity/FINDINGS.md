# Findings — GPUI Sidebar Table Parity

- **Baseline**: `main` @ `93a69053`
- **Nguồn phân tích**: `dbx_sidebar_table_analysis.md` (`t8y2/dbx` @ `e0ef86153753c23131baf04c5ffb0ba9e5f455bf`)

## Quan sát kiến trúc hiện tại

1. **`sidebar_view.rs` đã đạt 828 dòng** (`sidebar_model.rs`: 348 dòng, `sidebar_objects.rs`: 251 dòng). Mọi tính năng mới cần tách thành submodule nhỏ (`sidebar_menu.rs`, `sidebar_pins.rs`, `sidebar_peek.rs`, `sidebar_filter.rs`, `sidebar_vgroups.rs`) để tránh vi phạm clean-code threshold.
2. **`UiSchemaSummary` đã có sẵn một phần dữ liệu con cho Table**:
   - `UiTableSummary` đã có `columns`, `foreign_keys`, `row_count`.
   - `UiSchemaSummary` đã có `triggers` kèm `table_name` và `enabled`.
   - Vì vậy Đợt 1 (Peek Structure, SQL Gen, Copy Structure) và Đợt 2 (nhánh con Foreign Keys & Triggers) **không cần chờ sửa `protocol`/`runtime`**.
3. **Các dữ liệu cần bổ sung protocol/introspection ở Đợt 4**:
   - `indexes` theo bảng, `comment` của bảng, và `storage_bytes`. Cần query theo lô (bulk query theo schema/connection) để tránh N+1 khi schema có hàng nghìn bảng.
4. **Ràng buộc an toàn dữ liệu**:
   - `sidebar_model::drop_table_sql` hiện chỉ sinh SQL mở trong tab mới để người dùng review và chạy qua destructive-query confirmation. Các thao tác `Empty`, `Truncate`, `Rename`, `Vacuum`, `Maintenance` phải tuân thủ cùng nguyên tắc an toàn này và tôn trọng `connection.readonly` + `environment == production`.
5. **Khác biệt engine cần capability-gate rõ**:
   - SQLite không có `TRUNCATE TABLE` và không có `DROP TABLE ... CASCADE`.
   - PostgreSQL hỗ trợ `TRUNCATE ... CASCADE`, `DROP ... CASCADE`, `VACUUM (FULL, ANALYZE)`.
   - MySQL có `OPTIMIZE/CHECK/ANALYZE TABLE` và `AUTO_INCREMENT`.
   - Oracle/SQL Server cần kiểm tra capability độc lập, không suy diễn từ PG/SQLite.
