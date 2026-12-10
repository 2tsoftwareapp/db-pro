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
- [x] Hỗ trợ cú pháp `schema.table`, chế độ `Contains` / `Fuzzy` / `Regex` (hiển thị trạng thái regex không hợp lệ), highlight đoạn khớp, `Enter` mở bảng đầu tiên.
- [x] Thêm **Persistent Table Name Filters** (Include/Exclude wildcard theo connection/schema + badge `Filtered`).
- [x] Hiển thị nhánh con `Foreign Keys` và `Triggers` (với trạng thái disabled) dưới Table node kèm context menu con.
- [x] Unit tests + runtime capture cho Đợt 2.

## Đợt 3 — Multi-Selection, Phím tắt & Batch Operations
- [x] Thêm multi-selection (`Shift+Click`, `Cmd/Ctrl+Click`, `Esc` / Clear bỏ chọn) trong `SchemaSidebar`.
- [x] Thêm phím tắt khi focus cây (`Cmd/Ctrl+C`, `F2`, `Delete/Backspace`, `Esc`).
- [x] Thêm Batch actions (`Copy Names`, `Copy Qualified`, `Pin Selected`, `Ask Agent`, `Empty/Truncate/Drop` có Preview SQL + Production/Read-Only guard).
- [x] Unit tests + runtime verify trên SQLite.

## Đợt 4 — Metadata Enrichment, Virtual Groups & Engine Maintenance
- [x] Mở rộng `SchemaSummary` / `UiSchemaSummary` thêm `indexes` (chuyển tiếp trực tiếp từ bulk `IntrospectResult.indexes`, không N+1).
- [x] Hiển thị nhánh con `Indexes` (kèm `PK`/`UNIQ`/`IDX` tag và context menu `Copy Name` / `Drop Index…`).
- [x] Lưu bền vững + CRUD + UI cho **Table Virtual Groups** (tạo/xóa nhóm ảo giữ bảng thật, `Move to Group` đơn & batch, ẩn/hiện nhóm ảo).
- [x] Thêm lệnh bảo trì theo engine (`VACUUM` / `VACUUM ANALYZE` / `VACUUM FULL` / `ANALYZE` / `CHECK` / `OPTIMIZE` / `AUTO_INCREMENT`), capability-gated + Preview SQL.
- [x] Unit tests & runtime verify.

## Đợt 5 — Schema Lớn & Polish
- [x] Thêm tùy chọn `Settings` (`SidebarPreferences`: `info_mode`, `double_click_action`, `density`, `hidden_table_prefixes`) + giao diện chỉnh trực tiếp từ sidebar.
- [x] Sticky schema header khi cuộn danh sách dài.
- [x] Kiểm tra hiệu năng lọc/dựng cây với 5.000 bảng.
- [x] Visual acceptance matrix Light/Dark tại 1280×800, 1440×900, 1920×1080.
