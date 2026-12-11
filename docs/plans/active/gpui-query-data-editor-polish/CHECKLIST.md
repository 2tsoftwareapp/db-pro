# Checklist

Trạng thái: IMPLEMENTING

## Explorer sidebar (đã commit `f07679ce`, `f26f1f9b`)
- [x] Scrollbar luôn hiện, context menu cho bảng/cột/object, header gọn.
- [x] Lọc theo tên cột.
- [x] Oracle: introspect views/routines/triggers (Na21.Paas: 111/33/33).
- [x] Ask Agent + Drop Table… (mở SQL để review, chạy qua xác nhận destructive).
- [x] Điều hướng cây bằng bàn phím.
- [x] Nhóm bảng theo schema.
- [ ] Modify Table (port schema workbench egui; logic chuyển xuống `core`).
- [ ] Oracle: tải definition routine/trigger (`DBMS_METADATA.GET_DDL`) khi cần.

## Đợt 0: design tokens (PLAN §10)
- [x] Crate `db-pro-design-tokens`, egui re-export (giữ nguyên giá trị egui).
- [x] `gpui-app/src/app/tokens.rs`, thang chữ IDE 14/13/12/11, tiêu đề panel 16, trang 18.
- [x] Thay text size/radius viết cứng trong `gpui-app` (trừ giá trị theo zoom/editor font).
- [x] Guard trong `scripts/check-ui-architecture.sh`.
- [ ] Nâng chữ chrome (sidebar/tab/toolbar) 12 → 13 và chỉnh row height.
- [ ] Ảnh 1440×900 và 1920×1080.

## Tiếp theo (PLAN §7.4)
- [ ] Gom `select_top_snippet` về `core`, palette GPUI dùng limit đúng driver.
- [ ] Đợt 1: sửa ô kiểu spreadsheet + context menu grid.

## Data view — Batch 1 (2026-12-11)
- [x] §1 Cell: inline editor cho text, số, bool, enum, date/time, JSON và binary; Enter/F2/double-click, Esc, Tab/Shift+Tab, Shift+arrow, Set NULL; trạng thái selected/modified/invalid/read-only dùng theme.
- [ ] §1 Còn lại: Set DEFAULT vẫn disabled vì mutation protocol chưa có semantics cho cập nhật một ô về DEFAULT; tooltip lỗi và distinct-value suggestions chưa có.
- [x] §2 Row: row header, dấu new/modified/deleted, tint/strikethrough, duplicate, delete và Add row.
- [ ] §2 Còn lại: Ctrl-click và kéo chuột để chọn vùng chưa nối với sự kiện pointer của DataTable; model và phím tắt Ctrl+A/Shift+arrow đã có.
- [x] §3 Clipboard/context menu: TSV copy/copy headers/paste có validate và rollback; menu dùng chung cho chuột phải hàng/ô.
- [ ] §3 Còn lại: chưa có ảnh runtime menu; menu Paste/Set DEFAULT chưa được xác minh bằng thao tác chuột thật.
- [ ] §4 Record: Grid/Record, bố cục chuyển vị, PK/FK/nullable, chọn ô bằng click, editor text/bool/enum/date-time/binary, First/Prev/Row i of n/Next/Last và Ctrl+Shift+R đã có; một số trạng thái lỗi/read-only chưa đồng bộ hoàn toàn.
- [x] §5 Pending dock: dock cố định dưới grid với Review/Discard/Apply; bỏ edit bar phía trên.
- [x] An toàn: tái dùng stage → confirm → apply, PK-based và parameterized mutation; bảng không có PK hiện lý do và không cho sửa hàng.
- [x] Unit test selection/navigation/TSV/staging/enum/PK; build, clippy và test `db-pro-gpui` đạt.
- [ ] Chưa đạt toàn bộ gate: workspace fmt check phát hiện diff format sẵn có ngoài phạm vi; chưa thu ảnh context menu và loading/error/empty.
