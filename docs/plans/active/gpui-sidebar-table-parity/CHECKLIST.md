# Checklist — GPUI Sidebar Table Parity

Trạng thái: `IMPLEMENTING`
Baseline: `main` @ `93a69053`

## Đợt 1 — Context Menu, SQL Generation, Pinned Tables & Locate Active Tab
- [x] Tách `sidebar_menu.rs` / `sidebar_pins.rs` / `sidebar_peek.rs` để không làm phình `sidebar_view.rs`.
- [x] Thêm SQL template generator & capability flags trong `crates/core` (`SELECT`, `INSERT`, `UPDATE`, `DELETE`, `RENAME`, `EMPTY`, `TRUNCATE`, TSV/Markdown structure) + unit tests cho 5 dialect.
- [x] Nâng cấp Context Menu Table (gom nhóm Data / Structure / SQL / Copy / Organize / Danger; tôn trọng `readonly` và provider capability).
- [x] Thêm hộp thoại **Peek Structure** (read-only columns, FKs, triggers).
- [x] Thêm khu vực **Pinned Tables** theo `connection_id` (ghim/bỏ ghim, mở nhanh, lưu bền vững).
- [x] Thêm nút **Locate Active Tab** (định vị bảng đang mở ở Table Preview hoặc dưới con trỏ SQL Editor).
- [x] Unit tests + runtime capture Dark/Light cho Đợt 1.

## Đợt 2 — Tìm kiếm Nâng cao, Persistent Filters & Nhánh con Table
- [ ] Hỗ trợ cú pháp `schema.table`, chế độ `Contains` / `Fuzzy` / `Regex` (hiển thị trạng thái regex không hợp lệ), highlight đoạn khớp, `Enter` mở bảng đầu tiên.
- [ ] Thêm **Persistent Table Name Filters** (Include/Exclude wildcard theo connection/schema + badge `Filtered`).
- [ ] Hiển thị nhánh con `Foreign Keys` và `Triggers` (với trạng thái disabled) dưới Table node kèm context menu con.
- [ ] Unit tests + runtime capture cho Đợt 2.

## Đợt 3 — Multi-Selection, Phím tắt & Batch Operations
- [ ] Thêm multi-selection (`Shift+Click`, `Cmd/Ctrl+Click`, click trống bỏ chọn) trong `SchemaSidebar`.
- [ ] Thêm phím tắt khi focus cây (`Cmd/Ctrl+C`, `F2`, `Delete/Backspace`, `Esc`).
- [ ] Thêm Batch actions (`Copy Names`, `Show DDL`, `Ask Agent`, `Export Data`, `Empty/Truncate/Drop` có Preview SQL + Production/Read-Only guard + tự đóng tab bị xóa).
- [ ] Unit tests + runtime verify trên SQLite (và PostgreSQL nếu khả dụng).

## Đợt 4 — Metadata Enrichment, Virtual Groups & Engine Maintenance
- [ ] Mở rộng `UiTableSummary` thêm `indexes`, `comment`, `storage_bytes` (bulk query, không N+1; kiểm chứng độc lập PG và SQLite).
- [ ] Hiển thị nhánh con `Indexes` và thông tin phụ trên dòng Table (`hidden` / `row_count` / `comment` / `size`).
- [ ] Migration metadata SQLite + CRUD + UI cho **Table Virtual Groups** (tạo/sửa/xóa nhóm ảo, `Move to Group` đơn & batch, bật/tắt nhóm ảo).
- [ ] Thêm lệnh bảo trì theo engine (`VACUUM` / `ANALYZE` / `OPTIMIZE` / `AUTO_INCREMENT`), capability-gated + Preview SQL + Production Guard.
- [ ] Integration tests + runtime verify.

## Đợt 5 — Schema Lớn & Polish
- [ ] Thêm tùy chọn `Settings`: `sidebar_object_info_mode`, `sidebar_double_click_action`, `sidebar_density`, `sidebar_hidden_table_prefixes`.
- [ ] Sticky schema header khi cuộn danh sách dài.
- [ ] Kiểm tra hiệu năng lọc/dựng cây với 5.000 bảng.
- [ ] Visual acceptance matrix Light/Dark tại 1280×800, 1440×900, 1920×1080.
