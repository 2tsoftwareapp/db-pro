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
