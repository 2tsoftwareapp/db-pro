# Query editor + Data editor: DBX và GPUI hiện tại, gap và plan

Ngày: 2026-12-10
DBX tham chiếu: `t8y2/dbx` @ `43d5078` (clone tạm, Vue/CodeMirror). Nguồn: `apps/desktop/src/components/{editor,grid}`, `i18n/locales/en.ts` (mục `toolbar`, `editor`, `executionSummary`, `grid`).
DB Pro: `crates/gpui-app/src/query_workbench/*` trên `main` @ `186f16b8` .
Nguyên tắc từ `dbx-parity-and-differentiators/PLAN.md`: parity theo năng lực, không clone giao diện.

## 1. DBX có gì (tóm tắt theo khu vực)

### Query editor (`QueryEditor.vue` 3.9k dòng + 20 composable)
- Toolbar: chọn connection / catalog / database / schema ngay trên editor (có search, "Set default"), Run (selection hoặc statement ở caret), Run all, Stop, Explain / Explain Analyze / Actual plan, Format, Compress, Fold all, đổi keyword case, bật/tắt semantic diagnostics, INSERT column hints, Preview SQL, Save to library / Save file / Open file, Auto-commit ↔ Manual transaction + Commit / Rollback.
- Execution picker: Current SQL / Query at cursor (nested level) / All SQL; "Execute script from here"; chạy all không client timeout.
- Execution summary: bảng từng statement (status, rows, time, line:col), click để xem SQL, double-click nhảy tới editor; khi lỗi giữa script: Stop / Retry / Skip and continue / Skip all errors.
- Lỗi: "Locate error (line, col)", đổi query timeout / connection timeout ngay tại lỗi.
- Completion: bảng/cột/alias/hàm có mô tả, expand `*` thành cột, chọn nhiều cột bằng checkbox rồi chèn một lần.
- Context menu: execute selection/current/from-here, comment line/block, format/compress selection, fold, toggle case, đổi naming style, delimited list, ExPaste (clipboard → `IN (...)`), paste khôi phục SQL từ source code, compare with clipboard, multi-cursor (next occurrence / all occurrences), select/copy current statement, delete empty lines, send to AI, screenshot code.
- Panel phụ: Find/Replace (regex, case, whole word, in selection, chuyển sang "Find in results"), Go to line, Bookmarks gutter, Structure peek (bảng nổi, double-click chèn giá trị), Preview changes (dry-run UPDATE/INSERT/DELETE), SQL parameter dialog.
- An toàn: Danger confirm dialog, production / read-only unlock, unsaved-changes guard khi đóng tab / thoát app.

### Data grid / data editor (`DataGrid.vue` 20k dòng + ~60 component)
- Selection: chọn ô / vùng / cột / dòng; status bar thống kê vùng chọn (sum, avg, median, min, max, count, distinct).
- Copy: cell / row / column / TSV / JSON và "Copy extractor" (CSV, JSON array, SQL INSERT / UPDATE / DELETE / `IN` list / WHERE clause, pipe, pretty, DbUnit, PHP; tùy chỉnh quote, header, NULL text, định dạng ngày).
- Paging: page size (preset + custom, lưu làm mặc định), jump page, total rows (tính theo yêu cầu, ước lượng hoặc chính xác), load more, load all có xác nhận.
- Filter: quick search (filter hoặc highlight), filter theo cột từ header (distinct values + count, duplicates/uniques), filter builder (nhóm AND/OR, ~30 toán tử, bật/tắt từng rule, kéo thả thứ tự), WHERE tay, SQL preview của filter, lịch sử điều kiện. Phân biệt rõ filter local (trang đang tải) và filter server.
- Sort: header click (local hoặc database), sort builder nhiều cột + SQL preview.
- Cột: ẩn/hiện, ẩn cột toàn NULL/rỗng/giống nhau, freeze cột, auto-fit width, chế độ width, kéo đổi thứ tự (lưu được), go-to-column (fuzzy), formatter theo cột (datetime, number, mask, JSON path, FK display, template).
- Edit: sửa ô inline, editor theo kiểu (temporal picker, enum, boolean checkbox/dropdown), Set NULL, revert cell/row, undo/redo, add row / insert N rows / clone / paste as new rows / insert above/below, delete rows, bulk edit vùng chọn hoặc theo điều kiện (preview số dòng trước khi áp), generate value (UUID v4/v7, now, sequence, snowflake), status từng dòng (new/edited/deleted), Commit / Rollback, SQL preview của thay đổi, cảnh báo sửa bảng không có key (virtual row identifier).
- Cell detail: panel dưới/phải hoặc dialog, raw/formatted JSON, hex viewer, image/geometry preview, FK preview, value diff (original ↔ current), import/download binary.
- Khác: transpose (record view nhiều dòng), timing breakdown theo phase, grid snapshot, chart, export nhiều format theo scope (page / result / selection / all results).

## 2. GPUI hiện tại có gì

### Query editor (`view.rs`, `tab_state.rs`, `keyboard.rs`, `completion/*`)
- `EditorState` của gpui-kit: highlight theo dialect, completion schema/alias/CTE/FK (`completion/catalog.rs`), lint decorations + badge `{errors}E · {warnings}W`, snippet tab-stop, toggle comment, find in editor, status `Ln, Col`.
- Toolbar: Run (statement), Run Script, Cancel (Esc), Save / Save as, History, Saved queries, Snippets menu; badge `PROD`, `TX OPEN`.
- Explain tree (`explain_view.rs`), parameters panel (`parameters*.rs`), AI prediction (`prediction.rs`), format (`formatting.rs`).
- Xác nhận SQL nguy hiểm (`confirm-destructive-query`).
- Runtime: `RunQuery` / `RunQueryMulti` / `ExplainQuery` có `session_id` theo tab (transaction của tab), `CancelQuery`.

### Result grid (`results_view.rs`)
- gpui-kit `Table` + `TableDelegate`, cột resize được, sort local theo header, quick filter dòng đang có, tab theo statement, chart, record drawer, inspector (Raw / Pretty JSON / JSON Tree / Hex / Base64), copy cell / row (TSV) / column name.
- Selection: **một ô** (`selected_cell: Option<(row, col)>`).
- Result của query: **chỉ đọc**.

### Table data editor (`table_data_preview*.rs`, `table_data_edit*`, `table_data_filter*.rs`)
- Load server-side: `LoadTableData { limit, offset, filters, sorts }`; Previous / Next / Reload; "Rows a–b of n".
- Filter builder đơn giản: chọn cột + operator + value, chip AND (`table_data_filter.rs`).
- Edit: stage edit ô, Set NULL, Today/now, bool true/false, JSON viewer, Peek FK table, stage delete / undo delete, Add row (chọn mode từng cột), review diff, Apply (`ApplyTableChanges`) / Discard. Cần PK.
- Profile tab, Structure tab.

## 3. Gap (ưu tiên)

Cột "Runtime" cho biết có cần protocol/runtime mới không. PG = PostgreSQL, SL = SQLite.

### Must (luồng làm việc hằng ngày bị thiếu)

| # | Gap | Runtime | PG / SL | Ước lượng |
|---|---|---|---|---|
| M1 | Chọn vùng nhiều ô / dòng / cột + Ctrl+C ra TSV + thống kê vùng chọn ở status bar | Không | UI-only, cả hai | 1–1.5 ngày (phụ thuộc gpui-kit `Table` có range selection không) |
| M2 | Paging đầy đủ: page size picker, jump page, đếm tổng dòng theo yêu cầu | Có: lệnh count (`SELECT count(*)` với cùng filter) | Cả hai; count lớn trên PG nên có timeout/cancel | 1 ngày |
| M3 | Execution summary cho Run Script: bảng statement (status/rows/time/line), click nhảy editor, lỗi giữa chừng → Stop / Skip / Retry | Có thể: hiện `RunQueryMulti` chạy cả script; muốn Skip/Retry cần chạy từng statement hoặc thêm cờ continue-on-error | Cả hai; SL không có transaction lồng, ghi rõ | 1.5–2 ngày |
| M4 | Locate error: lỗi có vị trí → nhảy caret tới line:col | Cần position từ driver (PG có `position`; SL không) | PG supported, SL pending/partial | 0.5 ngày |
| M5 | Data editor: revert cell/row, clone row, insert nhiều dòng, paste as new rows, SQL preview của staged changes | Không (dùng `ApplyTableChanges` sẵn có) | Cả hai | 1.5 ngày |
| M6 | Filter builder: nhóm AND/OR, thêm toán tử (IN, BETWEEN, IS NULL, LIKE...), WHERE tay, SQL preview | Có: `UiTableDataFilter` hiện là list phẳng AND; cần cây điều kiện hoặc raw WHERE có kiểm tra an toàn | Cả hai; raw WHERE phải qua safety policy, không nối chuỗi | 2 ngày |
| M7 | Toolbar editor: chọn schema (đã có `schema` trong `RunQuery`) ngay trên editor, nút Explain / Explain Analyze, Format | Không | Explain Analyze PG; SL chỉ `EXPLAIN QUERY PLAN`, gate rõ | 0.5–1 ngày |
| M8 | Unsaved-changes guard khi đóng tab / thoát app | Không | n/a | 0.5 ngày |

### Should (tăng tốc thao tác)

| # | Gap | Runtime | Ước lượng |
|---|---|---|---|
| S1 | Cột: ẩn/hiện, freeze cột đầu, auto-fit, go-to-column | Không | 1 ngày |
| S2 | Copy as: INSERT / UPDATE / `IN (...)` / WHERE / JSON / CSV cho vùng chọn (dùng lại `result_export.rs` trong core) | Không | 1 ngày |
| S3 | Filter từ header cột: distinct values + count, "filter by this value", exclude value | Có: lệnh distinct-values có limit | 1 ngày |
| S4 | Cell editor theo kiểu: date/time picker, enum dropdown, bool checkbox; generate UUID / now | Không (enum cần metadata kiểu từ introspection) | 1–1.5 ngày |
| S5 | Bulk edit vùng chọn (cùng giá trị cho nhiều ô) | Không | 0.5 ngày |
| S6 | Manual transaction mode: công tắc Auto-commit / Manual, nút Commit / Rollback khi `TX OPEN` | Có thể: dùng `session_id` + gửi `COMMIT`/`ROLLBACK`; cần kiểm runtime có giữ connection theo session cho cả SL | 1 ngày + runtime verify |
| S7 | Editor: Go to line, Find/Replace đủ (regex, whole word, in selection), expand `*` thành cột, format selection, đổi keyword case | Một phần phụ thuộc gpui-kit `EditorState` | 1.5 ngày |
| S8 | Edit được result của query một bảng có PK (DBX cho sửa result) | Cần xác định bảng nguồn + PK của result; rủi ro sai bảng → P1 nếu sai | 2 ngày, làm sau M5 |

### Later / không làm bây giờ
- Copy extractor kiểu DbUnit / PHP, timing breakdown theo phase, grid snapshot, transpose nhiều dòng, value diff, highlight duplicates/nulls, column formatter, geometry/image preview, ExPaste, compare with clipboard, bookmarks, multi-DB execute, screenshot code, cloud sync.
- Lý do: ít dùng hằng ngày hoặc thuộc track khác (Track B / data tools).

## 4. Thứ tự làm đề xuất (bản đầu, đã thay bằng mục 7.4)

1. **Đợt 1 (grid nền, ~3 ngày):** M1 → S1 → S2. Cùng chạm `results_view.rs` + `table_data_table.rs`; làm selection model chung trước, rồi copy/cột dùng lại.
2. **Đợt 2 (data editor, ~3.5 ngày):** M5 → S4 → S5 → M2.
3. **Đợt 3 (filter, ~3 ngày):** M6 → S3. Cần chốt shape protocol trước (cây filter hay raw WHERE).
4. **Đợt 4 (editor + execution, ~4 ngày):** M7 → M8 → M4 → M3 → S7.
5. **Đợt 5 (transaction + sửa result, ~3 ngày + runtime verify):** S6 → S8.

Tổng: khoảng 16–17 ngày làm việc cho Must + Should, chưa tính runtime evidence 3 kích thước màn hình.

## 5. Việc cần chốt trước khi code

1. ~~gpui-kit `Table` có range / multi selection không.~~ Đã kiểm (`gpui-component-0.12.0/src/table`): **không**. `TableEvent` chỉ có `SelectRow` / `SelectColumn` / `SelectCell` / `DoubleClicked*` một phần tử. Có sẵn: `Column::fixed(Left/Right)` (freeze, S1 rẻ), `movable`, `resizable`, `TableDelegate::context_menu` và `render_th` (S3 header popover làm được). → M1 cần selection model riêng trong `query_workbench` (anchor + đọc modifier Shift/Ctrl lúc nhận `SelectCell`), tự vẽ highlight vùng trong `render_td`. Giữ ước lượng 1.5 ngày.
2. Filter protocol (M6): cây `And/Or` có typed value, hay cho raw WHERE. Raw WHERE dễ hơn nhưng phải qua safety policy.
3. Script execution (M3): giữ `RunQueryMulti` một lệnh rồi stream event theo statement, hay UI tự chạy từng statement. Cách sau làm được Skip/Retry nhưng mất atomicity của script.
4. Manual transaction trên SQLite (S6): runtime có giữ một connection cho `session_id` không.

## 6. Độ tỉ mỉ UI: vì sao chỗ to chỗ nhỏ

Quét `query_workbench/` + `query_workbench.rs` (bỏ tests). Chưa có ảnh chụp mới: ảnh trong `artifacts/` là từ 02/12, trước activity rail và sidebar mới, nên không dùng làm bằng chứng. Kết luận dưới đây dựa trên code; cần chụp lại để xác nhận (mục 8).

### Bằng chứng

| Hạng mục | Hiện trạng | Hệ quả nhìn thấy |
|---|---|---|
| Cỡ chữ | rem = `font.size` 14 của theme (`app/theme.rs:14`, gpui-component `root.rs:770` gọi `set_rem_size`), nên `text_xs()` = 10.5px, `text_sm()` = 12.25px. Workbench thực tế dùng 7 cỡ: 10, 10.5 (`text_xs` ×12 + `px(10.5)`), 11 (×11), 12 (×41), 12.25 (`text_sm`), 13 (×3), 14 (×4). Cả app thêm 15, 16, 18, 22. Chữ phụ chỗ dùng `text_xs()` (10.5) chỗ dùng `px(12.)`: cùng vai trò nhưng lệch 1.5px | Tiêu đề khu vực có 3 cỡ: 14 (`table_data_preview_view.rs:246`, `table_data_profile_view.rs:469`, `cell_inspector_view/dialog.rs:91`), 13 (`schema_view.rs:112`), 12.25 (`result_chart/view.rs:303`) |
| Cỡ control | 118 chỗ `.xsmall()`, 11 chỗ `.small()`. Toàn bộ `.small()` nằm ở thanh sửa ô (`table_data_edit_view/row_controls.rs`) và thanh staged changes (`staged_changes.rs`) | Đây đúng là chỗ "to hơn": thanh edit chen giữa filter bar (xsmall) và grid với input/nút cao hơn |
| Bo góc | Theme đã có `radius: 6`, `radius.lg: 8` (`app/theme.rs:16-17`), nhưng code vẫn hard-code 2 / 3 / 4 / 6 / 8 / 999 px ở 15 file. Chỉ 11 chỗ đọc từ theme | Chip, badge, card, panel bo góc lệch nhau |
| Khoảng cách | `gap_2` ×77, `gap_1` ×45, `gap_1p5` ×20, `gap_3` ×10, `gap_0p5` ×4, cộng `gap(px(8.))`. Padding có 20 biến thể (`p_2`, `px_3`, `py_1p5`, `pl_8`, `px(px(8.))`, …) | Toolbar này dày, toolbar kia thưa; khoảng cách giữa label và control không đều |
| Kích thước cố định | 233 lần gọi `px(…)` thô; input sửa ô rộng cố định `px(240.)`, date picker `px(160.)`, panel `h(px(260.))` | Không co giãn theo 1280 / 1920; ô dài bị cắt, màn rộng thì thừa chỗ trống |
| Token | `gpui-app` không có token typography / spacing / control height. Theme chỉ có màu, `mono_font.size: 13`, radius | Mỗi view tự chọn số, nên lệch là chuyện tất yếu chứ không phải lỗi riêng lẻ |

### Gốc rễ

Không có thang kích thước chung, nên mỗi view tự đặt số. Sửa từng chỗ sẽ lệch lại. Phải có token trước, rồi thay dần.

### Hướng sửa (đợt 0, làm trước các đợt tính năng)

1. Thêm module token trong `crates/gpui-app/src/app/theme.rs` (hoặc `app/ui_scale.rs`):
   - Chữ 4 cấp: `caption 11`, `body 12`, `body_strong 12 semibold`, `title 13 semibold`. Editor/grid dùng `mono_font.size` của theme.
   - Control 1 cấp cho workbench: `xsmall` ở toolbar, thanh edit, filter, pagination. `small` chỉ dùng cho dialog.
   - Khoảng cách 3 bước: `gap_1` (trong cụm), `gap_2` (giữa control), `gap_3` (giữa khu vực). Padding panel cố định `px_3 py_2`.
   - Bo góc chỉ đọc `theme.radius` / `radius.lg`; pill dùng `rounded_full`.
   - Chiều cao chuẩn: toolbar, status bar, header grid, row grid.
2. Thay theo file, mỗi file một commit nhỏ: `row_controls.rs`, `staged_changes.rs` trước (chỗ lệch dễ thấy nhất), rồi `results_view.rs`, `table_data_preview_view.rs`, `view.rs`, `explain_view.rs`, `table_data_profile_view.rs`, `cell_inspector_view/*`.
3. Thêm kiểm tra vào `scripts/check-ui-architecture.sh`: chặn `text_size(px(` và `rounded(px(` mới trong `crates/gpui-app` trừ khi có `// ui-rules:`. Ghi luật vào `RULES.md` (mục GPUI).
4. Ước lượng: token + 2 file đầu ~0.5 ngày; quét hết workbench ~1.5 ngày; kiểm tra tự động ~0.5 ngày.

## 7. Đánh giá UX theo tác vụ

Phương pháp: đi từng tác vụ hằng ngày của người dùng DB IDE, đếm thao tác và đối chiếu 10 heuristic Nielsen. So với DBX ở cùng tác vụ. Dựa trên code, chưa test với người dùng thật; mục 8 nêu cách xác nhận.

### 7.1 Đếm thao tác

| Tác vụ | GPUI hiện tại | DBX | Nhận xét |
|---|---|---|---|
| Sửa 1 ô rồi lưu | Double-click ô → thanh edit mở **phía trên grid** (`table_data_preview_view.rs`: header → filter → edit controls → status → grid), không phải tại ô → gõ → bấm `Stage change` → bấm `Apply` → xác nhận dialog = 5 bước, mắt rời khỏi ô | Theo source/i18n (chưa chạy thử): sửa tại ô → Enter → Commit | Lớn nhất. Sửa xa ô làm mất ngữ cảnh dòng/cột; `Stage change` là bước thừa khi chỉ sửa một ô |
| Chỉ bấm chọn một ô | Thanh row controls hiện ra ngay khi có `selected_cell` (`table_data_edit_view.rs:35`), chen phía trên grid nên **grid bị đẩy xuống** mỗi lần bấm ô đầu tiên, và biến mất/hiện lại theo selection | Không xảy ra | Layout nhảy: lỗi cảm giác "chỗ to chỗ nhỏ" rõ nhất khi dùng thật |
| Sửa 10 ô trong một cột | Lặp 10 lần luồng trên (trừ Apply) | Chọn vùng → bulk edit, hoặc sửa liên tục bằng Tab/Enter | Không có chọn vùng, không có điều hướng phím kiểu bảng tính |
| Xem kết quả query rồi sửa | Không được: result chỉ đọc. Phải mở bảng từ sidebar, filter lại cho ra đúng dòng | Sửa thẳng trên result nếu có key | Mất ngữ cảnh query vừa viết |
| Lọc bảng theo 2 điều kiện | Chọn cột → operator → value → Add, lặp lại; chỉ AND | Filter builder, filter từ header, hoặc gõ WHERE | Đủ dùng cho trường hợp đơn giản; OR hoặc IN phải chuyển sang tab Query |
| Copy 3 cột × 20 dòng sang Excel | Không làm được trong grid (chỉ copy 1 ô hoặc 1 dòng); phải Export | Chọn vùng → Ctrl+C | Tác vụ rất thường gặp |
| Tìm lỗi trong script 10 câu | Chạy → mỗi câu một tab `Statement n`, đọc lỗi, tự tìm dòng trong editor | Bảng tóm tắt, click nhảy tới dòng lỗi, Skip / Retry | Không có định vị lỗi |
| Đi tới trang 50 của bảng | Bấm `Next` 49 lần | Gõ số trang | Thiếu jump page và tổng số dòng |

### 7.2 Theo heuristic

| Heuristic | Đánh giá | Bằng chứng |
|---|---|---|
| Trạng thái hệ thống rõ ràng | Khá | Có `Loading…`, `Applying staged changes…`, badge `TX OPEN` / `PROD`, `Ln, Col`, số lỗi lint. Thiếu: tổng số dòng, thời gian chạy theo statement trong một bảng |
| Khớp thói quen | Yếu | Người quen DBeaver / DataGrip / Excel kỳ vọng sửa tại ô, Tab / Enter để đi tiếp, chọn vùng + Ctrl+C. GPUI không làm theo các quy ước này |
| Kiểm soát và thoát lỗi | Khá | Có Discard, Undo delete, Review diff, Cancel query (Esc). Thiếu revert từng ô, undo/redo nhiều bước, cảnh báo khi đóng tab chưa lưu |
| Nhất quán | Yếu | Double-click ở result = mở inspector, ở table data = sửa ô: cùng thao tác, hai nghĩa. Cỡ chữ và control lệch (mục 6) |
| Phòng lỗi | Tốt | Xác nhận SQL nguy hiểm, cần PK mới cho sửa, dialog xác nhận khi Apply, badge PROD |
| Nhận ra thay vì nhớ | Trung bình | Toolbar editor có hiện phím tắt (`Run · …`, `Cancel · Esc`), nhưng grid và thanh edit thì không. Grid không có context menu: `results_view.rs` và `table_data_table.rs` không implement `TableDelegate::context_menu` dù gpui-kit hỗ trợ |
| Linh hoạt / hiệu quả | Yếu | gpui-kit đã có phím mũi tên / PageUp / PageDown để di chuyển ô (`table/state.rs`), nhưng không có luồng sửa bằng phím (Enter sửa, Tab sang ô kế, Esc huỷ). Không chọn vùng, không bulk edit, không jump page |
| Tối giản | Trung bình | Thanh edit, staged changes, filter và pagination xếp thành nhiều dải ngang chồng nhau dưới grid, làm vùng dữ liệu bị thu hẹp |
| Thông báo lỗi | Trung bình | Lỗi hiện trong statement tab, nhưng không định vị được dòng/cột và không có gợi ý xử lý |
| Hướng dẫn | Tốt | Empty state có câu hướng dẫn ("Run a query to view results", "Row edits need a primary key.") |

### 7.3 Kết luận

1. **Vấn đề UX lớn nhất là luồng sửa dữ liệu, không phải thiếu tính năng.** Sửa xa ô, thêm bước `Stage change`, thanh edit chen trên grid làm grid nhảy, không chọn vùng. Đây là tác vụ thường gặp nhất, nên ưu tiên hơn filter builder hay execution summary.
2. **UI lệch là vấn đề hệ thống:** không có token kích thước. Làm đợt 0 (token) trước, nếu không mỗi tính năng mới sẽ thêm số lệch.
3. **Double-click hai nghĩa** cần chốt một quy ước: đề xuất double-click = sửa ở mọi grid sửa được, inspector mở bằng Space / nút. Result chỉ đọc thì double-click = inspector.
4. **Điểm mạnh nên giữ:** phòng lỗi (xác nhận SQL nguy hiểm, PK bắt buộc, review diff, PROD), empty state có hướng dẫn. DBX nhiều tính năng hơn nhiều nhưng dồn vào menu và dialog; không nên chép mật độ đó.

### 7.4 Ảnh hưởng tới thứ tự làm (thay mục 4)

0. **Đợt 0, UI token và đồng bộ kích thước (~2.5 ngày)**: mục 6.
1. **Đợt 1, sửa dữ liệu kiểu bảng tính (~4 ngày)**: sửa tại ô (inline editor trong `render_td`), Enter sửa / Tab sang ô kế / Esc huỷ, bỏ bước `Stage change` (sửa là stage luôn, ô đổi màu), Ctrl+S = Apply; thanh edit không chen trên grid nữa (bỏ layout nhảy); chọn vùng + Ctrl+C (M1); context menu trên grid; thống nhất double-click; ẩn/freeze cột (S1).
2. **Đợt 2, data editor còn lại (~3.5 ngày)**: revert ô/dòng, clone, insert nhiều dòng, SQL preview (M5); ô theo kiểu (S4); bulk edit (S5); paging (M2); copy as (S2).
3. **Đợt 3 filter (~3 ngày)**: M6, S3.
4. **Đợt 4 editor + execution (~4 ngày)**: M7, M8, M4, M3, S7.
5. **Đợt 5 (~3 ngày + runtime verify)**: S6, S8.

Tổng: khoảng 20 ngày làm việc, chưa tính chụp runtime evidence.

## 8. Cần làm để xác nhận kết luận

1. Sau khi Codex xong round 2: build `nice -n 19 cargo build -p db-pro-gpui -j 4`, chụp query/result/table data/edit bar/staged changes ở 1280×800, 1440×900, 1920×1080, light + dark. So ảnh với bảng mục 6.
2. Đo thời gian thật cho 3 tác vụ ở 7.1 (sửa 1 ô, sửa 10 ô, copy vùng) trên GPUI, so với egui đang ship và DBX (`~/.tirai/dbx` có bản chạy được).
3. Nếu có người dùng thật: nhờ 1–2 người làm 3 tác vụ đó, ghi chỗ họ khựng lại.

## 9. Quy trình khi bắt đầu

- Tạo `docs/plans/active/gpui-query-data-editor-parity/` (PLAN / CHECKLIST / FINDINGS / VERIFICATION) từ file này khi đợt 1 bắt đầu. Hiện chưa tạo, để không đụng working tree đang có Codex sửa sidebar.
- Mỗi đợt: test trong `tests/<stem>_tests.rs`, gate `cargo check -p db-pro-gpui` + test crate; runtime capture 1280×800 / 1440×900 / 1920×1080, light + dark, normal / loading / error / empty.
- PG và SL ghi riêng supported / partial / pending cho từng mục có runtime.

## 10. Đợt 0 cụ thể: dùng chung con số token egui ↔ GPUI

Nguồn: `crates/ui/src/theme/tokens/primitive.rs` (egui). Các con số là `pub const f32` thuần:
spacing `SPACE_XXS..6XL` (2–64), radius `RADIUS_XS..FULL` + alias theo component, font size
`FONT_SIZE_*` (11–32), icon `ICON_*` (12–24), stroke, shadow, duration. Chỉ phần `FontId`/`Color32`
phụ thuộc egui.

Ràng buộc: `gpui-app` không được phụ thuộc `db-pro-ui` (kéo egui vào binary GPUI).

Kế hoạch (~1.5 ngày):
1. Tạo crate `crates/design-tokens` (không dependency), chuyển toàn bộ `pub const` số từ
   `primitive.rs` sang. `primitive.rs` re-export (`pub use db_pro_design_tokens::*`), giữ nguyên API
   egui; `font_*() -> FontId` ở lại egui và đọc hằng số từ crate mới. Gate: test + build `db-pro-native`.
2. GPUI: `crates/gpui-app/src/app/tokens.rs` bọc hằng số thành `Pixels` (`space_sm() = px(SPACE_SM)`),
   map radius vào theme Kit (`radius`, `radius.lg`) thay vì hardcode.
3. Chốt thang chữ cho GPUI: egui body 15 / label 13 / caption 12 / badge 11; GPUI đang dùng 7 cỡ
   (10.5, 11, 11.5, 12, 12.25, 13, 14). Gom về 4 cỡ lấy từ egui (11 badge, 12 caption, 13 label/body, 15 tiêu đề) — body 13 thay
   vì 15 vì workbench dày đặc; ghi lý do trong `tokens.rs`.
4. Thay dần `px()` viết cứng trong `query_workbench` (sidebar, toolbar, grid header) bằng token;
   thêm grep check vào `scripts/check-ui-architecture.sh` cấm `text_size(px(` và `rounded(px(` mới
   trong `crates/gpui-app`.
5. Chụp light/dark 1280×800, 1440×900, 1920×1080 trước/sau.
