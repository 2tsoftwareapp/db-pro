# Dọn code Query Editor và Data Grid — Plan

State: REVIEW
Branch: `claude/project-thread-h20x65`

## Mục tiêu

Tách các hàm quá lớn trong `query_workbench` trước khi dựng lại giao diện theo Stitch, không đổi hành vi.

## Phạm vi

| Hàm | Trước | Sau |
|---|---|---|
| `handle_table_preview_key` | 148 dòng, ~49 nhánh | `table_data_preview_keys.rs`, tách theo phím tắt, chế độ sửa và di chuyển |
| `render_record_view` | 331 dòng | `table_data_record_view.rs`, tách theo điều hướng, trường và loại editor |
| `render_result_toolbar` | 154 dòng | Tách thành phần tóm tắt và từng nút |
| `render_query_tabs` | 179 dòng | Tách menu chuột phải, nút bên phải và form đổi tên |
| `render_overflow_toolbar` | 110 dòng | Danh sách `overflow_actions` |
| `on_execution_event` | 118 dòng | Tách ghi message, áp dụng event và query chờ transaction |
| `ShortcutChord::matches_keystroke` | ~18 nhánh | Tách `is_zoom_in` |

## Ngoài phạm vi

- `activity_rail.rs`, `islands_shell.rs`, `status_bar.rs`: được viết lại ở nhánh khung app.
- `islands_welcome_center.rs`, `workspace_tabs_view.rs`: chỉ mang nguyên commit `cda44f6` của PR #664 sang, vì thiếu nó thì `cc-scan` đang fail trên `main`.
- Runtime, protocol và hành vi database.

## Provider

PostgreSQL và SQLite: không ảnh hưởng, chỉ sửa tầng giao diện.
