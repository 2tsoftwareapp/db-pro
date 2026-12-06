# GPUI Kit Migration — Feature Trace & Status Matrix

- **Cập nhật lúc:** 2026-12-06
- **Branch / Commit:** `main` (đã hoàn tất audit & nâng cấp UX/Layout/Clean Code toàn bộ mục **A → I**)
- **Trạng thái tổng thể:** **Milestones 1–8 + UX/Layout Audit A→I Hoàn tất (Verified & Visual-Checked)** · **Milestone 9 (Gỡ `egui`/`eframe`) Đang giữ theo kế hoạch**
- **Binary:** `db-pro-gpui` (`crates/gpui-app`), chạy song song với `db-pro-native` (`crates/native-app`).

---

## 1. Trạng thái Quality Gates & Kiểm chứng

| Hạng mục | Kết quả | Chi tiết |
|---|---|---|
| `cargo +nightly fmt --all -- --check` | **PASS** | 0 diff toàn workspace |
| `cargo +nightly check --workspace --locked` | **PASS** | 9/9 crates |
| `cargo +nightly clippy --workspace --all-targets -- -D warnings` | **PASS** | 0 warnings / 0 errors toàn workspace |
| `cargo +nightly test --workspace --locked` | **PASS** | 100% pass toàn workspace (bao gồm `db-pro-core` 608, `db-pro-infrastructure` 248, `db-pro-app` 810, `db-pro-gpui` 106 + 7 smoke) |
| `bash scripts/check-ui-architecture.sh` | **PASS** | Tuân thủ component-first & theme tokens |
| `python3 tools/cc-scan.py crates/gpui-app --fail-on error` | **PASS** | **0 error** trên toàn bộ 217 files của `crates/gpui-app` |
| Gate 2 Independent Review (3 Shards) | **PASS** | `0 P0`, `0 P1`, `5 minor P2` |
| Runtime Visual Capture (macOS) | **PASS** | Đã chụp & soi 13 màn hình (Light & Dark; `1280×800`, `1440×900`, `1920×1080`); phát hiện & sửa 2 lỗi layout (`Settings` switch overflow, `Palette` scope chip clipping) |

### Ma trận kiểm chứng Database Provider

| Provider | Trạng thái | Bằng chứng |
|---|---|---|
| **SQLite** | **PASS (Live)** | `runtime_sqlite_end_to_end_smoke` + `gpui_binary_capture_query_smoke` + 13 ảnh chụp trên `capture-sample.sqlite` |
| **PostgreSQL 18** | **PASS (Live)** | `pg_integration --ignored`: 44/44 passed |
| **MySQL** | **PARTIAL** | `mysql_fixture_matrix`: 3/3 passed (`mysql_integration` 17 tests ignored — chưa cấu hình root không mật khẩu) |
| **SQL Server** | **PENDING** | Chưa chạy live integration tests |
| **Oracle** | **PENDING** | Chưa chạy live integration tests |

---

## 2. Danh sách tính năng chi tiết (Feature Trace)

### A. IDE Shell, Theme & Trải nghiệm tổng thể

| ID | Tính năng | Trạng thái | Source chính | Ghi chú / Kiểm chứng |
|---|---|---|---|---|
| `SH-01` | Dual Brand Theme: **Crisp Studio (Light)** & **DBX Charcoal (Dark)** | Done | `crates/gpui-app/src/app/theme.rs`, `preferences.rs` | Đã kiểm chứng ảnh chụp Light & Dark; hỗ trợ override `DB_PRO_GPUI_THEME` |
| `SH-02` | `ReduceMotionPreference` | Done | `crates/gpui-app/src/app/theme.rs`, `settings/view.rs` | Bật/tắt trong Settings → Appearance & Motion |
| `SH-03` | Vertical Activity Rail (`48px`) | Done | `crates/gpui-app/src/app/activity_rail.rs` | Chuyển nhanh giữa Query, Builder, Compare, Data Tools, Files, AI Agent, Saved Tasks, Monitoring, Security, Server Admin, DB Objects, Backup, Settings |
| `SH-04` | Slim Top Bar (`38px`) & Multi-Connection Workspace Tabs | Done | `crates/gpui-app/src/app/query_view.rs`, `workspace_tabs_view.rs` | Mở nhiều connection song song, đóng/chuyển tab, nút `+ Connections`, `Cmd+K`, toggle theme, chuông thông báo |
| `SH-05` | Status Bar (`26px`) | Done | `crates/gpui-app/src/app/status_bar.rs` | Hiển thị tên connection, driver badge, đường dẫn/host, trạng thái gần nhất, thời gian thực thi, số dòng, vị trí con trỏ `Ln/Col`, encoding `UTF-8` |
| `SH-06` | Centralized Toast Notifications & `FeedbackLog` (50 mục) | Done | `crates/gpui-app/src/app/notifications.rs`, `runtime_events.rs` | Gom thông báo kết nối, truy vấn, backup, tác vụ; chống nhân đôi toast Backup |
| `SH-07` | Đa ngôn ngữ (`rust-i18n`, 5 ngôn ngữ) | Done | `crates/gpui-app/locales/{en,vi,zh,ja,ko}.yml`, `app/i18n.rs` | Chuyển nóng `en`, `vi`, `zh`, `ja`, `ko` trong Settings → Language |
| `SH-08` | Khôi phục phiên làm việc (`gpui-session.json`) | Done | `crates/gpui-app/src/app/session_restore.rs`, `startup.rs` | Ghi atomic; tự động mở lại connection, section, draft SQL tabs khi khởi động; không kẹt khi reconnect lỗi |

### B. Điều hướng, Phím tắt & Cài đặt

| ID | Tính năng | Trạng thái | Source chính | Ghi chú / Kiểm chứng |
|---|---|---|---|---|
| `NV-01` | **Quick Open** (`Cmd/Ctrl+P`, `Cmd/Ctrl+K`) | Done | `crates/gpui-app/src/app/command_palette.rs` | Tìm kiếm chấm điểm theo 6 scope: `All`, `Tables`, `Columns`, `Queries`, `Connections`, `Files`; sinh SQL quote đúng dialect |
| `NV-02` | **Command Palette** (`Cmd/Ctrl+Shift+P`) | Done | `crates/gpui-app/src/app/command_palette.rs` | Chạy lệnh IDE, chuyển section, chạy query/script, đổi theme, chèn snippet có tab-stop |
| `NV-03` | Customizable Keybindings (25 lệnh + Live Key Recorder + phát hiện xung đột) | Done | `crates/gpui-app/src/app/keybindings.rs`, `settings/keybindings_view.rs` | Ghi phím trực tiếp, hiển thị tên lệnh xung đột, lưu vào Settings |
| `NV-04` | Settings Panel (6 mục) | Done | `crates/gpui-app/src/settings.rs`, `settings/view.rs` | General, Appearance & Motion, Editor (font size, tab width), Data Grid (page size), Keybindings, Language |

### C. Quản lý Kết nối (Connections Hub)

| ID | Tính năng | Trạng thái | Source chính | Ghi chú / Kiểm chứng |
|---|---|---|---|---|
| `CN-01` | Connections Hub + Tìm kiếm & Lọc theo Driver / Environment | Done | `crates/gpui-app/src/app/connection_list_view.rs` | Lọc theo PostgreSQL, SQLite, MySQL, SQL Server, Oracle & Development, Staging, Production |
| `CN-02` | Connection Editor (CRUD, Test, SSL, Environment, Secrets) | Done | `crates/gpui-app/src/connection_editor.rs`, `app/connection_editor_view.rs` | Hỗ trợ SSL mode, lưu mật khẩu an toàn (keyring / encrypted-file store) |
| `CN-03` | Startup Default Connection | Done | `crates/gpui-app/src/settings/view.rs`, `app/startup.rs` | Ghim hoặc gỡ connection mặc định khi mở app |

### D. Query Workbench & SQL Editor

| ID | Tính năng | Trạng thái | Source chính | Ghi chú / Kiểm chứng |
|---|---|---|---|---|
| `QW-01` | Multi-tab SQL Editor + Quản lý tab (New/Close/Reopen) | Done | `crates/gpui-app/src/query_workbench/{tabs.rs, tabs_view.rs, document.rs}` | Nhiều tab truy vấn độc lập trên mỗi connection |
| `QW-02` | Dialect-aware SQL Syntax Highlighting & Lint Diagnostics | Done | `crates/core/src/domain/sql_syntax.rs`, `crates/gpui-app/src/query_workbench/highlighter.rs` | Tô màu từ khóa, hàm, số, chuỗi, comment; đánh dấu cảnh báo lint |
| `QW-03` | Schema / CTE / Alias / FK Autocomplete | Done | `crates/gpui-app/src/query_workbench/completion.rs`, `completion/catalog.rs` | Gợi ý bảng, cột, alias, CTE, join FK; đã sửa edge case CTE chưa đóng |
| `QW-04` | `SnippetSession` (Tab-stop & Mirror Editing) | Done | `crates/gpui-app/src/query_workbench/snippet_session.rs`, `app/snippets.rs` | Di chuyển `Tab` / `Shift+Tab`, đồng bộ mirror placeholder kể cả khi xóa rỗng |
| `QW-05` | Toggle Line Comment (`Cmd/Ctrl+/`) | Done | `crates/gpui-app/src/query_workbench/comment.rs` | Comment/uncomment nhanh theo dòng hoặc vùng chọn |
| `QW-06` | Run Statement, Run Script, Format SQL, Suggest (AI), Save | Done | `crates/gpui-app/src/query_workbench/{view.rs, keyboard.rs}` | Hỗ trợ nhiều statement trong một tab (`Statement 1`, `Statement 2`, ...) |
| `QW-07` | **EXPLAIN Plan Tree** | Done | `crates/gpui-app/src/query_workbench/explain_view.rs` | Hiển thị cây kế hoạch thực thi, chi phí, nút nóng |
| `QW-08` | Schema Explorer Sidebar | Done | `crates/gpui-app/src/query_workbench/{sidebar_view.rs, sidebar_objects.rs}` | Duyệt Tables, Views, Funcs, Triggers, cột, lọc nhanh, mở Schema overview / Table preview |

### E. Data Grid, Inspector, Column Profile & Export

| ID | Tính năng | Trạng thái | Source chính | Ghi chú / Kiểm chứng |
|---|---|---|---|---|
| `DG-01` | Result Grid & Table Data Preview (Data / Profile / Structure) | Done | `crates/gpui-app/src/query_workbench/{results_view.rs, table_data_preview.rs, table_data_preview_view.rs, table_data_table.rs, table_data_structure_view.rs}` | Sắp xếp theo kiểu dữ liệu (NULL xếp cuối), lọc dòng hiển thị, phân trang, chỉnh sửa staged inline, Add row |
| `DG-02` | **Value Inspector** & **Record Inspector** Drawer | Done | `crates/gpui-app/src/query_workbench/cell_inspector_view.rs` | Xem chi tiết ô theo `Raw`, `Pretty JSON`, `JSON Tree`, `Hex`, `Base64`, xuất bytes; xem toàn bộ bản ghi theo dạng dọc |
| `DG-03` | **Column Profiling** (`Profile` tab) | Done | `crates/gpui-app/src/query_workbench/table_data_profile_view.rs` | Thống kê null rate, distinct count, min/max, numeric stats |
| `DG-04` | Multi-format Export & Copy | Done | `crates/core/src/application/result_export.rs`, `crates/gpui-app/src/query_workbench/export.rs` | Xuất `CSV`, `TSV`, `JSON`, `.xlsx`, `Markdown`, `SQL INSERT`; Copy Cell / Row / Visible rows giữ đúng filter, sort, staged edits |

### F. Biểu đồ & Trực quan hóa dữ liệu

| ID | Tính năng | Trạng thái | Source chính | Ghi chú / Kiểm chứng |
|---|---|---|---|---|
| `CH-01` | **Chart Engine** (`Bar`, `Line`, `Area`, `Scatter`, `Pie`) | Done | `crates/core/src/domain/chart_engine.rs`, `crates/gpui-app/src/query_workbench/result_chart.rs` | Chọn trục X, Y, Series (multi-series Line/Area `MultiSeriesPlot`), Aggregation (`None`, `Sum`, `Avg`, `Count`, `Min`, `Max`), tooltip hover trực quan |

### G. ER Diagram

| ID | Tính năng | Trạng thái | Source chính | Ghi chú / Kiểm chứng |
|---|---|---|---|---|
| `ER-01` | Interactive ER Canvas (Dot-grid, Pan/Zoom, Fit View) | Done | `crates/gpui-app/src/query_workbench/schema_diagram_view.rs`, `pan.rs`, `table_node.rs` | Thẻ bảng có badge `PK`/`FK`/`NN`, kiểu dữ liệu, nút `View rows`, giữ layout metadata v6 & import layout cũ |
| `ER-02` | FK Edge Routing (Bezier / Orthogonal) & Cardinality Labels | Done | `crates/gpui-app/src/query_workbench/schema_diagram_view/edges.rs` | Tách đường FK song song, hỗ trợ self-referential FK, nhãn `N:1 col -> col`, bảng chú thích cuối canvas |
| `ER-03` | Live Minimap | Done | `crates/gpui-app/src/query_workbench/schema_diagram_view/minimap.rs` | Hiển thị toàn cảnh các bảng và khung viewport hiện tại |

### H. Saved Tasks & Scheduler

| ID | Tính năng | Trạng thái | Source chính | Ghi chú / Kiểm chứng |
|---|---|---|---|---|
| `TK-01` | Saved Tasks CRUD (SQL, Export, Backup, Maintenance) | Done | `crates/gpui-app/src/saved_tasks.rs`, `saved_tasks/{view.rs, editor_view.rs}` | Lọc `All` / `Active connection` / `Orphaned`, import legacy tasks an toàn |
| `TK-02` | In-app Scheduler (`50ms..300s`) & Run History | Done | `crates/gpui-app/src/saved_tasks/scheduler.rs` | Chặn chạy khi target connection đang mở transaction, áp dụng destructive-policy guard, ghi lịch sử Succeeded/Failed |

### I. Các Panel Chức năng Phụ (Secondary Panels)

| ID | Tính năng | Trạng thái | Source chính | Ghi chú / Kiểm chứng |
|---|---|---|---|---|
| `SP-01` | AI Agent & Confirmation Flow | Done | `crates/gpui-app/src/agent.rs`, `agent/{view.rs, confirmation_view.rs}` | Đồng bộ theme & xác nhận thao tác nguy hiểm |
| `SP-02` | Visual Query Builder | Done | `crates/gpui-app/src/query_builder.rs`, `query_builder/{view.rs, clauses_view.rs}` | Dựng mệnh đề trực quan |
| `SP-03` | Schema Compare | Done | `crates/gpui-app/src/schema_compare.rs`, `schema_compare/view.rs` | So sánh schema giữa các kết nối |
| `SP-04` | Data Tools (Import / Export / Transfer / Write) | Done | `crates/gpui-app/src/data_tools.rs`, `data_tools/{view.rs, transfer_view.rs, write_view.rs}` | Chuyển dữ liệu, ghi hàng loạt |
| `SP-05` | Workspace SQL Files & Git Status | Done | `crates/gpui-app/src/files.rs`, `files/{view.rs, git_view.rs}` | Quản lý file `.sql` và trạng thái Git |
| `SP-06` | Monitoring (Overview, Workload, Maintenance) | Done | `crates/gpui-app/src/monitoring.rs`, `monitoring/{view.rs, workload_view.rs, maintenance_view.rs}` | Theo dõi tải, bảo trì |
| `SP-07` | Security (Roles, RLS Policies, Details) | Done | `crates/gpui-app/src/security.rs`, `security/{view.rs, roles_view.rs, rls_view.rs, details_view.rs}` | Quản lý role và Row-Level Security |
| `SP-08` | Server Admin (Settings, Audit) | Done | `crates/gpui-app/src/server_admin.rs`, `server_admin/{view.rs, settings_view.rs, audit_view.rs}` | Cấu hình server & audit log |
| `SP-09` | Database Objects (Event Triggers, FDW, Replication) | Done | `crates/gpui-app/src/db_objects.rs`, `db_objects/{view.rs, event_trigger_view.rs, fdw_view.rs, replication_view.rs}` | Quản lý đối tượng nâng cao |
| `SP-10` | Backup & Restore | Done | `crates/gpui-app/src/backup.rs`, `backup/view.rs` | Sao lưu & khôi phục |

### J. Kiểm thử & Hạ tầng Chụp ảnh

| ID | Tính năng | Trạng thái | Source chính | Ghi chú / Kiểm chứng |
|---|---|---|---|---|
| `QA-01` | Deterministic macOS Capture Harness (`DB_PRO_CAPTURE_TO`) | Done | `crates/gpui-app/src/app/capture.rs` | Zero-overhead khi tắt; hỗ trợ 9 `CaptureState`, auto-seed SQLite sample DB, kiểm chứng qua `gpui_binary_capture_query_smoke` |

---

## 3. Hạng mục còn mở (Open / Next Milestones)

| ID | Hạng mục | Trạng thái | Ghi chú |
|---|---|---|---|
| `M9-01` | Gỡ bỏ `crates/ui`, `crates/app`, `crates/native-app` (egui cutover) | **Pending** | Giữ nguyên theo `AGENTS.md` cho đến khi bạn xác nhận chuyển `db-pro-gpui` thành binary phát hành chính thức |
| `EXT-01` | Chạy live integration tests cho MySQL (full 17 tests), SQL Server, Oracle | **Pending** | Cần môi trường DB container/server tương ứng |
| `BASE-01` | Xử lý 3 test lỗi có sẵn trong `db-pro-infrastructure` & 1 clippy warning trong `crates/app` | **Done** | Đã sửa triệt để: 2 test SQLite revocation chạy qua `dispatch_transaction_guarded`, 1 test MySQL khớp `sqlx::raw_sql(`, 1 clippy warning ở `query_helpers.rs`; toàn workspace 0 warning & 100% test pass |
