# Findings

## F1 — GPUI Kit cần compiler mới hơn repo đang ghim (P1, đã xử lý cho lát cắt đầu)

- Repo ban đầu ghim Rust `1.95.0`; spike với GPUI Kit `0.12.0` không biên dịch trên Rust `1.96.1` do `gpui-pre-macros 0.3.15` gọi `str::trim_prefix`.
- Rust stable mới nhất theo thông báo chính thức ngày 2026-11-27 là `1.100.1`; spike `cargo +1.100.1 check` thành công trước khi tích hợp.
- Đã nâng pin compiler; cần tiếp tục chạy toàn bộ quality gates trước khi coi thay đổi tương thích hoàn tất.

## F2 — UI/runtime protocol ban đầu gắn trong crate egui (P1, đã đóng phần protocol)

- `db-pro-protocol` hiện sở hữu các type, `UiCommand`, `UiEvent` và `TaskBridge`; `db-pro-ui::runtime` giữ facade tương thích.
- Đã tách command/event translator sang `db-pro-ui-adapter`; `db-pro-native` giữ facade tương thích.
- Đã chuyển generic command/event pumps sang `db-pro-ui-adapter`; native chỉ giữ nhánh file-picker. GPUI hiện tải danh sách connection metadata qua `TaskBridge` và xử lý loading, lỗi lệnh, empty, results.
- Đã thêm form GPUI tạo/sửa connection và lệnh tải full config khi sửa; chưa runtime-verify test/save/edit.
- Còn mở: chưa chạy SQL trên PostgreSQL/SQLite từ GPUI; các màn hình còn lại và kiểm chứng provider riêng vẫn chờ.
- Query workbench có success/error/cancel/destructive-confirm runtime evidence trên SQLite. Saved query tải/reload, lưu mới, mở lại SQL, đổi tên/xóa sau xác nhận, chuyển giữa folder/Unfiled; folder rỗng xóa được sau xác nhận còn folder có query bị chặn. Query history đọc metadata theo connection, hiển thị record sau execution và chạy lại qua safety gate. PostgreSQL query path chưa được xác minh; editor intelligence, tabs, PostgreSQL schema-selector runtime, typed parameters and full result interactions remain open. GPUI đã nối schema introspection/selection vào query commands; xem F6.

## F4 — Persisted history không phân biệt query bị hủy (P2, còn mở)

- `QueryHistory` trong runtime metadata chỉ lưu `success: bool` và lỗi; không lưu trạng thái `Cancelled` riêng như UI history hiện có.
- GPUI hiển thị record `success=false` là `Failed`; không suy đoán canceled từ nội dung lỗi. Cần quyết định/migrate status ở source of truth trước khi tuyên bố parity history.

## F5 — Xóa folder không dọn saved queries đang tham chiếu tên đó (P2, đã xử lý)

- `SavedQuery.folder` là `Option<String>`; metadata lưu tên folder trong `saved_queries.folder`, không có foreign key. `delete_folder` chỉ xóa dòng folder, không cập nhật query đã lưu. Source blobs: `crates/core/src/domain/history.rs` `56b829795d5fab55d1435ea34e07dd909323d7ac`, `crates/infrastructure/src/meta/schema.rs` `d8ff016cd6f77c39ad9ede9b3f32a6c9f1d830ca`, `crates/infrastructure/src/meta/saved_query_repo.rs` `50de720dd14fa621664d4deef7217bab129a7bb2`.
- Đã thêm Move bằng cách lưu lại cùng saved-query ID với folder đích; Unfiled lưu qua `folder=None`. Xóa folder chạy một DELETE có `NOT EXISTS`, trả conflict nếu folder còn query; UI cũng chỉ bật nút khi query list đã tải và folder rỗng, rồi yêu cầu xác nhận. Source blobs ở handoff increment mới trong `AGENT_EVIDENCE.md`.
- SQLite runtime đã chuyển query qua hai folder và Unfiled, xóa folder rỗng, đồng thời query vẫn còn. PostgreSQL metadata/provider chưa được kiểm chứng độc lập.

## F3 — Cả hai toolkit cần chạy song song trong thời gian chuyển đổi (đã chấp nhận)

- GPUI và egui có event/render model riêng; component tree không thể thay dần bằng cách nhúng widget của toolkit kia.
- Migration được thực hiện ở mức binary/surface: binary GPUI song song trong thời gian phát triển, rồi cutover cuối cùng sau khi hoàn tất và xác minh các luồng.

## F6 — PostgreSQL schema selector chưa có runtime evidence (P1, còn mở)

- GPUI chỉ dựng selector sau khi `IntrospectSchema` trả schemas và capability của PostgreSQL xác nhận named schemas; `public` được chọn mặc định nếu có. Schema đã chọn đi theo cả `RunQuery` và `RunQueryMulti`. Source blobs: `query_workbench.rs` `6fee012de2aa5041ff38685fd4af519bf19a18a5`, `schema.rs` `ec7898eae939d9b7f6b28975197a2001641b7521`, `view.rs` `982eb2c8c112d81d7b42f4a3cad7c07c27460c42`.
- Runtime semantics dùng task-local schema rồi đặt Postgres `search_path`; SQLite không có named-schema capability và introspection trả `main`. Source blobs: `capabilities.rs` `ce75454566c570ebb4daf39be4f27d4a405bf757`, `search_path.rs` `5a4cdb0bcf10e8647ed1ca52ce8a9cb2759bbc9e`, `introspect.rs` `ce50f23283e88529e415d5e28c1c03a2c4aecb95`.
- SQLite `SELECT 1` chạy qua GPUI sau thay đổi, nhưng không có PostgreSQL listener (`pg_isready` không phản hồi) và Kiri không có container đang chạy. Cần runtime-verify PostgreSQL custom schema/search path trước khi đóng provider gate.

## F7 — Major dependency releases còn bị manifest giới hạn (P2, còn mở)

- `cargo update` đã đưa lockfile tới bản mới nhất tương thích với các ranges hiện tại; workspace check trên toàn bộ crate đạt. Các lát riêng đã nâng SQLx/rusqlite/ipnetwork, `sqlparser`, crypto cohort, `reqwest`, `criterion`, `rand`, `mockall`, Tiberius, `rust_xlsxwriter`, `rust-i18n`, `lucide-icons`, `futures-lite` và `android_system_properties`. `keyring` đã được nâng lên 4.2.0 và `muda` lên 0.22.1 trong lát 2026-12-03. Dry run mới báo 0 bản tương thích còn lại; `generic-array` cần một lát crypto migration riêng, còn major releases cần xử lý riêng gồm `eframe`, `egui`, `egui_kittest` và `rfd`.
- Registry hiện báo `generic-array` 1.4.5 là bản mới nhất toàn bộ; 0.14.9 là bản mới nhất của nhánh API cũ. Workspace vẫn dùng 0.14.7 vì `crypto-common` 0.1.7 ghim chính xác `=0.14.7`; `cargo tree --locked -i generic-array@0.14.7 --workspace` xác nhận các consumers ở SQLx MySQL, GPUI `oo7` và Oracle crypto stack. Không đổi lockfile chỉ để ép một major không tương thích; nâng các consumers trong một lát crypto riêng có kiểm chứng.
- `keyring` 3.6.3 trên Linux dùng keyutils làm cache và Secret Service làm persistent store. `keyring` 4.2.0 tách API core khỏi store providers; Linux dùng adapter riêng để giữ thứ tự ghi, rollback, cache-read, fallback-read và xóa của cấu hình cũ. Check/build Linux qua; runtime credential round-trip và cross-target compile chưa được xác minh.
- Xử lý các major/version constraints thành những lát riêng, hoặc gỡ dependency khi lát cutover loại bỏ egui; không tuyên bố yêu cầu latest package đã khép khi các bản này chưa được giải quyết.

## F14 — SQLx/rusqlite latest API compatibility (P2, compile-verified)

- Nâng `sqlx` lên 0.9.1, `rusqlite` lên 0.43.0 và `ipnetwork` lên 0.21; đồng bộ `libsqlite3-sys` về một bản 0.40.0. SQLx SQLite driver không được bật vì DB Pro dùng rusqlite cho SQLite; bật cả hai sẽ xung đột `links = "sqlite3"`.
- Vá SQLx 0.9 owned-SQL audit ở connector sau `QueryService` safety-policy validation, giữ bind arguments cho values, chuyển `describe` sang `SqlStr`; vá iterator/progress-handler API mới của rusqlite.
- Source blobs: `Cargo.toml` `d8314b499e6089e252de51c6355757365a95bf0c`, `Cargo.lock` `acfc5975d2b72fadd09c338094a764a92125875a`; MySQL connector `59316a0ed2f5bdaa8705b98c0bcfbf702a623838`; PostgreSQL connector `f5fa985f29c47715de8f5577a1e857a49ab013e1`; cross-connection SQL `c3a9bf447ba42416deddaebd68557d6554aa6cb2`; SQLite actor `0641669d4b431e8503af9c8d423714434e6b292c`, dispatch module `26945d0a35d9c9b217fe4303441ce063604e32f0`, query mapper `5ecf58a30c50546be52eb99bd3e0f99fca50e7e0`.
- `cargo +stable check --locked --workspace` đạt trên Rust 1.100.1. Chưa chạy test hoặc kết nối runtime; PostgreSQL/SQLite/Oracle runtime độc lập vẫn là các cổng còn mở.

## F15 — GPUI SQL editor had no completion provider (P2, SQLite runtime verified)

- Added a GPUI Kit `CompletionProvider` registered through each tab's `EditorState`. The catalog offers SQL keywords and the schema summary's schemas, tables, views, columns and functions; quoted strings and comments suppress suggestions. Ctrl/⌘+Space opens the Kit's caret-anchored menu, whose built-in arrow/Enter/Escape behavior remains intact.
- The implementation is split into the provider (`completion.rs`, 110 lines), catalog (`completion/catalog.rs`, 244 lines) and SQL lexical state scanner (`completion/lexical.rs`, 108 lines), keeping the query view and tab state as wiring points rather than putting the feature in a large view module.
- UI/UX review selected GPUI Kit's native completion menu and a short editor hint. Runtime review found repeated “Column” text clipped useful type details, so entries now show `table · type` to keep the metadata visible in the compact menu.
- SQLite runtime used an isolated database with a `customers` table. Manual completion after `SELECT ` showed the table's columns; arrow-down + Enter replaced the current prefix with `display_name`. Captures were inspected in Light and Dark at 1280×800, 1440×900 and 1920×1080 under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-sql-completion/`.
- Source blobs: `completion.rs` `64485436b694e1b2b7697c93ac4237ae3566ee0a`; `completion/catalog.rs` `b6bf930a47e525bdb29234f01a359f2578c52a6d`; `completion/lexical.rs` `6e7df34f2be6c1db398e1401b3bf9d8cd5811194`; tab wiring `tab_state.rs` `a652b66bb5d76c2c52710a81401a34b89f588284`; catalog loading `schema.rs` `6dd4f0e01ada88aa7f2b5f8b96e631849d55607c`; editor wiring `view.rs` `ccc2caf3ed5a9ec561b80d3fb553a46f807190b2`; baseline HEAD `72a3ab4c4015afa20518e836f07054a1faf71efe`.
- PostgreSQL, MySQL and Oracle completion runtime remain unverified. The current provider is an initial context-aware completion slice, not full SQL parser/alias/CTE parity with the egui editor.
# Query tabs UX and session boundary (2026-12-02)

- Decision: use GPUI Kit `TabBar` in folder style and put it directly above the SQL editor. Keep `+ New query` in the tab bar suffix so opening a document does not add a separate toolbar row; editor, schema selection, parameter inputs/values, running request, errors and results are held by the tab so switching does not mix query state.
- Scope boundary: tab selection/addition and per-tab state are implemented. Each run now carries the tab ID as `session_id`; transaction begin/commit/rollback state is tracked per tab. Closing a tab with an open or pending transaction is blocked because no provider session-close command exists. Do not claim provider transaction parity until that lifecycle is implemented and verified.
- UX review: co-locating tabs with their editor makes ownership clear and preserves result space. The active tab has a close action; dirty SQL asks before discard, while running/transaction tabs explain why closure is blocked. History/saved-query loads reset the dirty baseline, and a successful save marks only its saved snapshot clean. Xvfb interaction and Light/Dark captures were inspected at the three required sizes; keyboard-only/accessibility and desktop compositor behavior remain unverified.

## F8 — GPUI query commands shared the empty provider session key (P1, source fix applied)

- `with_query_session(None, ...)` leaves the active query session unset. PostgreSQL/MySQL `SessionSlot` maps an unset session to the empty-string key, so once GPUI had multiple tabs, a transaction opened by one tab could be reused by another.
- GPUI now sends each `QueryTab.id` in both `RunQuery` and `RunQueryMulti`. This separates provider session keys by tab. Release build and SQLite runtime query succeeded with the ID present; SQLite does not implement the held-connection session slot.
- PostgreSQL/MySQL transaction isolation, commit/rollback behavior and disposal remain unverified. Do not mark session parity complete until those providers are exercised and the close lifecycle is implemented.

## F9 — GPUI query tabs had no close/recovery path (P2, source and UI fix applied)

- The tab cap was 50 but no tab could be closed. Dirty SQL had no discard confirmation, and switching to saved/history SQL left the prior content's dirty state ambiguous.
- Added an active-tab close action, confirmation before discarding edited SQL, and clear guards for running queries and open/pending transactions. The last tab is replaced with a fresh blank query tab. Saved/history loads reset the baseline; successful Save query stores the submitted SQL snapshot as clean, preserving newer edits made while saving.
- Transaction-control statements are recognized after driver-aware splitting and settled against each statement's result, so a multi-statement batch can leave the owning tab open or closed consistently.
- Runtime UI interaction and close-confirmation rendering are verified on SQLite. Provider transaction semantics and session teardown remain pending; closing a tab holding a transaction is deliberately blocked until an explicit close-session path exists.

## F10 — GPUI query cancellation required a button click (P2, source and runtime fix applied)

- The running state exposed only a Cancel button. Long-running SQL could not be stopped from the focused editor without moving to the mouse.
- Escape now cancels only when it bubbles from the SQL editor while that tab has a running request. GPUI Kit's editor keeps Escape for inline completion, selection and popup dismissal; other controls retain their own behavior. The Cancel action advertises `Esc`.
- SQLite recursive query cancellation stopped the request, changed status to `Query cancelled` and refreshed history. The running state was visually inspected in both themes at all three required sizes. PostgreSQL runtime remains pending.

## F11 — GPUI query editor had no SQL formatting action (P2, source and SQLite runtime fix applied)

- The GPUI query editor could execute and edit SQL but had no Format action. Reusing the formatter in `db-pro-ui` directly would pull the egui UI crate into the GPUI binary.
- Moved the dialect-neutral formatter into `db-pro-core`; the existing egui API delegates to it, and GPUI calls the same implementation. The Format SQL action formats the selection when present or the full document otherwise, restores the selection/caret, and records the replacement in TextareaState's undo history.
- SQLite runtime formatted `select id,label from demo where id=1 order by id` into clause lines, Ctrl+Z restored the original text, and Ctrl+Enter returned the row. Result captures were visually inspected in Light and Dark at 1280×800, 1440×900 and 1920×1080.
- PostgreSQL/MySQL/Oracle formatting and editor completion remain unverified; the shared formatter is conservative and only splits its supported clause keywords.


## F12 — Query workbench used a generic Textarea (P2, editor component migration applied)

- The SQL surface used GPUI Kit `Textarea`, so it lacked the code editor's line-number gutter and editor-specific accessibility semantics.
- Replaced it with GPUI Kit `Editor` backed by `EditorState`; added the label `SQL query editor`. Existing formatting, keyboard execution and cancellation paths now target `EditorState`.
- SQLite runtime verified format, undo, Ctrl+Enter execution and Escape cancellation. The result view and editor were visually checked in Light/Dark at 1280×800, 1440×900 and 1920×1080. The gutter improves line tracking while keeping the first result visible at 1280×800.
- SQL completion is still pending; PostgreSQL/MySQL/Oracle editor behavior is not established by SQLite evidence.


## F13 — GPUI shell concentrated bootstrap, state and forms in `main.rs` (P2, refactor applied)

- The shell file had 968 lines; `render_connection_editor` was 298 lines and clean-code scan reported three blocking function-size/complexity findings. This made connection behavior hard to review in the incremental migration.
- Reduced `main.rs` to the binary entry point. Moved shell/runtime state to `app.rs`, connection/query views to `app/`, and field visibility/rendering/validation to `connection_fields.rs`. Split the connection form into engine, transport, options, feedback and action helpers; split list rows into details/actions.
- Existing connection list and new-connection form rendered in Xvfb with the release binary. Light/Dark captures at 1280×800, 1440×900 and 1920×1080 were visually checked; scrollable form body and fixed action footer remained aligned.
- Scoped clean-code scan now reports 100/100 with zero findings; package check, locked release build, targeted rustfmt and `git diff --check` pass. No tests added or run. Runtime create/test/edit and provider behavior remain pending.


## F16 — Query history collapsed cancellation into failure (P2, source fix applied)

- The core history model stored only `success: bool`; `QueryService` persisted `DbError::QueryCancelled` through the generic failed-statement path, and the UI adapter consequently mapped it to `Failed`. The protocol and GPUI history view already supported `Cancelled`, but the state was lost before persistence.
- Added `QueryHistoryStatus`, grouped repository input in `NewQueryHistory`, persisted status in metadata schema migration v5, retained the legacy `success` column, and migrated existing `success = 0` rows to `failed`. Single-query and multi-query cancellation now persist as `cancelled`; a typed `was_cancelled` flag survives transaction errors whose final database outcome is unknown.
- Workspace all-targets compile, Clippy, scoped clean-code scan and native/GPUI release builds pass. Tests were not executed and no provider runtime was exercised; existing metadata migration and cancellation status still require runtime verification.


## F17 — GPUI query workbench had no searchable table browser (P2, source slice applied)

- The connection's schema summary was already loaded for completion and the PostgreSQL schema selector, but the GPUI query header exposed no way to browse table metadata.
- Added a searchable table picker beside the schema control. Selecting a table shows its columns, data types, primary-key marker and nullability. The implementation reuses the connection-scoped `UiSchemaSummary` and keeps state/render helpers split across small functions.
- UX decision: put discovery in the existing query header so table lookup is close to the SQL editor; show details only after a table is selected so the default editor/results layout keeps its space. Reuse GPUI Kit's searchable Select and theme tokens.
- `db-pro-gpui` locked check, release build and Clippy pass; scoped clean-code scan reports 100/100 with no findings. SQLite populated, empty and introspection-error states are runtime-verified; 18 Light/Dark captures across the three states and three required sizes were inspected. PostgreSQL states and schema-loading capture remain pending.

## F18 — GPUI query workbench could not preview table rows (P2, source slice applied)

- Selected tables exposed metadata only. The runtime already supported safe paginated reads through `LoadTableData`, but the query workbench did not offer a row preview.
- Added a separate read-only preview with 50-row pages, total-row range, Reload, Previous/Next, and Back to query. The preview is blocked while a query is running or any query tab owns an open/pending transaction. It reuses the runtime command and GPUI Kit `DataTable`; no SQL is generated and no write path is reachable from this view.
- UX review: kept table details and View rows together, moved preview into its own focused screen, and preserved the query editor when returning. Visual verification found duplicate error text; status now says `Load failed` and the detailed database error appears once.
- Locked package check, release build and Clippy pass; scoped clean-code scan is 100/100. SQLite runtime verified 50-row pagination, return-to-query state, empty table and dropped-table error. PostgreSQL/Oracle, loading capture and 1920×1080 GPUI evidence remain pending; see `VERIFICATION.md`.

## F19 — GPUI table preview had no text-column filtering (P2, source slice applied)

- The read-only table preview paginated all rows but had no way to narrow a large result to matching text.
- Added a small filter state module and a separate GPUI Kit filter view. Users choose a text column, enter a Contains value, apply it, and clear it; applying resets pagination and displays the filtered total. Existing typed `LoadTableData` filters are reused, with no SQL assembled in the UI.
- UX review: kept the filter controls at the top of the focused preview, limited the column picker to text types supported by Contains, and gave the empty filtered result a distinct explanation. New source is split across focused modules rather than extending the query-workbench god file.
- Stable locked package check, release build, Clippy and scoped clean-code scan pass. SQLite runtime verified a 15-row match for `display_name contains 5` and Clear restoring 1–50/60; screenshots are in `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-browser/table-filter/`. PostgreSQL/Oracle and larger-size/theme evidence remain pending.

## F20 — GPUI table preview had no column sorting (P2, source slice applied)

- The preview could filter and paginate but always requested an empty sort list, so users could not order rows across the full table.
- Enabled GPUI Kit `DataTable` header sorting and pass the selected column/direction through the existing typed `UiTableDataSort` and `LoadTableData` request. Each sort starts again at offset zero; the third header action clears the sort. The filter remains active alongside sorting.
- UX decision: use the familiar, labelled column-header sort control instead of adding another toolbar row; sorting stays server-side so page boundaries do not corrupt the order. The 50-row response bound remains unchanged and no local full-result sort is added.

## F21 — GPUI table preview had no staged typed editing (P2, source slice implemented; runtime pending)

- The GPUI preview could inspect and filter rows, but could not edit data. The existing runtime already exposes `LoadTableInfo` and `ApplyTableChanges`; the preview had not connected either path.
- Added a staged typed editor for text, bool, integer/decimal/float, UUID, date/time/timestamp, and JSON values. Changes use original primary-key identity and explicit Apply or Discard. Read-only connections, missing PKs, PK/generated/identity columns, truncated values, invalid values, and binary/unknown types are blocked. `Set NULL` is separate and limited to nullable columns, preserving literal text `NULL`. Staged values follow the row across paging/filter/sort; unknown mutation outcomes hide the overlay and require a live reload before discard.
- UX decision: keep the editor and staged-count/actions above the grid so users can review pending writes before Apply and the table layout does not change while editing. The slice uses existing GPUI Kit `Input`, `Button`, and theme tokens; no raw egui or ad-hoc SQL was added.
- Verification boundary: package check, Clippy, targeted rustfmt, clean-code scan, and release build passed. The Phase 5 binary-cell editor remains unimplemented. SQLite, PostgreSQL, and Oracle runtime behavior plus the Light/Dark viewport matrix remain unverified; see `VERIFICATION.md`.
- Follow-up: the binary-cell source editor was added in F23. Provider runtime and visual verification remain pending.

## F22 — Dependency refresh has a crypto version pin (P2, migration pending)

- `cargo +stable update --dry-run --verbose` found `pin-project-lite` 0.2.19 as a compatible patch and newer candidates for several direct dependencies. The lockfile now uses 0.2.19.
- Direct crypto consumers now use `aes-gcm` 0.11.1, `argon2` 0.6.0 and `sha2` 0.11.3. The `aes-gcm` upgrade deprecated `from_slice`; `encryption.rs` now uses fallible constructors/conversions and passes workspace check and Clippy with warnings denied.
- Forcing `generic-array` 0.14.9 still fails because `crypto-common` 0.1.7 pins 0.14.7 exactly. The current blocker path is `oracle-rs` 0.1.7 → `aes` 0.8.4 → `cipher` 0.4.4; SQLx MySQL and GPUI's `oo7` also retain 0.14.7 consumers. Do not force the lockfile past these declared constraints.
- Major dependency refresh remains open. Candidate versions and compiler/API compatibility must be checked per migration slice, then validated with locked builds.

## F24 — GPUI table schema preview omitted foreign-key mappings (P2, source slice implemented; runtime pending)

- Selected-table details showed columns and constraints but omitted relationships, although `UiTableSummary` already carries `foreign_keys` and source/target column names.
- Added a separate focused GPUI view module that lists source columns, target table and target columns. The relation list is capped and scrollable; empty lists add no UI. No SQL or provider behavior changed.
- UX decision: show relationships only after a table is selected and keep them below the compact column list, avoiding more controls in the query header.
- Stable locked GPUI package check, targeted rustfmt and scoped clean-code scan pass. SQLite/PostgreSQL runtime and visual matrix are pending; Oracle schema capability remains unsupported by its current capability preset.

## F23 — GPUI table preview could not edit binary cells (P2, source slice implemented; runtime pending)

- `UiCell::Bytes` already crosses the protocol as bounded hex, and the existing UI adapter decodes it into bytes for typed mutations. The GPUI editor blocked all binary columns despite this safe path being available.
- Added a GPUI Kit multiline hex editor for BLOB/RAW/binary/bytea columns. It accepts optional `\\x`/`0x` prefixes and whitespace, requires complete hex-byte pairs, caps input at the 32 KiB runtime transport limit, and rejects truncated source cells. Empty bytes remain `\\x`; `Set NULL` remains a separate nullable-only action. Writes still use the existing staged `ApplyTableChanges` path.
- UX review: large binary values use a multiline field rather than the one-line editor, with concise format guidance and a distinct blank-versus-NULL explanation. The existing staged count and explicit Apply/Discard review gate remain in place. GPUI Kit `Textarea` and existing theme tokens are reused.
- Source verification passes check, Clippy, release build, rustfmt and scoped clean-code scan. No tests were run. SQLite/PostgreSQL/Oracle mutation runtime and Light/Dark viewport captures remain pending; Xvfb previously created no GPUI application window.
- Stable locked package check, release build, Clippy, targeted rustfmt and scoped clean-code scan pass. SQLite runtime verified descending/ascending/clear; six sorted captures were inspected at Light/Dark 1280×800, 1440×900 and 1920×1080. PostgreSQL/Oracle runtime remain pending.

## F25 — GPUI had no full-schema table directory (P2, source slice implemented; runtime pending)

- Source evidence: `view.rs:287-288` blob `acbcda04572a609f63c43e11eef40ba7c44524c0`; `schema_overview_view.rs:13-42` blob `81ad7cde1ad093b54eccd7e43dce9c19a726b17f`; `schema_overview_view/table_card.rs:10-58` blob `46980b91f25fe63a247cbd526a81360b1fe8bbb2`.
- The GPUI workbench exposed one searchable table picker and selected-table details, but had no overview of all tables or direct row-preview actions from a schema directory.
- Added a separate schema overview screen with a virtualized GPUI Kit list, table/column/relationship counts, row counts when available, and a View rows action that reuses the existing guarded preview. Empty schemas have an explicit state.
- UX decision: preserve the compact query header and put broad schema browsing on a focused screen; virtualization bounds mounted rows for large schemas. Row details remain in the existing selected-table view.
- This directory is not the ER canvas migration: it does not draw relationships or provide pan/zoom/layout controls. Provider runtime and visual evidence remain pending. Oracle schema browsing now includes owners visible through `ALL_TABLES`; foreign-key DDL remains capability-disabled.

## F26 — GPUI schema directory had no relationship graph (P2, neighborhood slice implemented; runtime pending)

- Source evidence: workbench routing `view.rs` blob `e2db749e13f0797523ae856a6dcb67cce756deb6`; directory action `schema_overview_view/table_card.rs` blob `5f40778b82e3f16fc367cec7832684defb7512ac`; diagram composition/layout/renderers are recorded by exact blob in `VERIFICATION.md`.
- Added a focused relationship map for a chosen table: up to four related nodes, six directed FK edges, self-reference loops, column summaries and a text list of visible FK column mappings. Neighbor de-duplication uses a HashSet while preserving discovery order. View rows continues through the existing transaction/read safety gate. GPUI's re-exported Canvas primitive paints connectors; GPUI Kit buttons/labels and theme tokens render the controls and nodes.
- UX decision: open the local FK neighborhood from the virtualized table directory and keep the query editor state intact; use scroll for the fixed map viewport and disclose omitted tables/edges. Canvas overview is bounded to avoid mounting an entire large schema.
- This is not full ER parity. Drag/persisted layout, pan/zoom controls, richer selection/search and runtime/visual proof remain open. Oracle FK catalog introspection is implemented for visible owners, but Oracle runtime validation remains pending; foreign-key DDL stays disabled.
- The ER perf-audit script reports runtime measurement as pending; it cannot measure the native painter statically. The fixed neighborhood bounds visible rendering, but no 200+ table timing evidence was collected.

## F27 — ER neighborhood had no zoom controls (P2, controls implemented; runtime/visual pending)

- Source evidence: workbench zoom state `query_workbench.rs` blob `b5fa117c6e4af8ab5f38b60612572a9d47f9e0bd`; table-directory entry resets zoom in `schema_overview_view/table_card.rs` blob `0f98f02d794aeef0971fb49b7920758e5d138f3d`; canvas controls and gestures are in `schema_diagram_view.rs` blob `38169ded24253e203b216a1d2d4442f5e4535a4d`, with scale math `zoom.rs` blob `ba2c2a347aee4ce0e02a594e5f1f57af4a23d525` and geometry updates in `edges.rs` / `table_node.rs` (exact blobs in `VERIFICATION.md`).
- Added accessible zoom out, percentage/reset and zoom in buttons, bounded from 75% to 150%; Ctrl/Cmd+wheel and trackpad pinch change zoom. Normal scroll and scrollbars remain available to navigate the oversized graph. Node dimensions, typography, positions and FK connector geometry scale together.
- UX decision: keep zoom controls beside the focused table heading; reset on opening another table so the user starts from a predictable scale. Keep regular scrolling for navigation and reserve modified wheel/pinch for zoom.
- Check, Clippy, release build, rustfmt and scoped clean-code scan passed. No runtime or visual interaction evidence was collected, so the gesture behavior and layout at all required sizes remain pending. Drag-to-pan, node dragging, saved layout and large-schema selection/search remain open.

## F28 — ER neighborhood could only move through scroll (P2, bounded drag-to-pan implemented; runtime/visual pending)

- Source evidence: pan state is `schema_diagram_view/pan.rs` blob `24c9a38a3dcfc056d1db36022f689444563218bd`; the canvas handles middle-button input in `schema_diagram_view.rs` blob `45c0a3c34ed7c7545e060364ce2bb466f5238d4a`; nodes and connectors share the offset in `table_node.rs` blob `f1e788ce5ffeda2bf48fc9300eaff8857d2eced4` and `edges.rs` blob `c3f896fb1bd44d384d063739d21a0e324a7906c5`.
- Added bounded middle-button drag to move the diagram; ordinary left-click remains available for View rows, and wheel/trackpad scrolling still pans the scrollable viewport. Opening another table resets pan along with zoom.
- UX decision: middle-drag avoids stealing primary clicks from table actions; existing scroll and scrollbars remain the discoverable/default way to navigate. Tooltip explains the alternate pan gesture.
- Check, Clippy, release build, rustfmt and scoped clean-code scan passed. No runtime/visual interaction evidence was collected; node dragging, saved layout and large-schema selection/search remain open.

## F29 — ER nodes could not be rearranged (P2, session-level dragging implemented; persistence/runtime pending)

- Source evidence: workbench owns node-layout state in `query_workbench.rs` blob `6551220fd65b5dcb3f280ea41f28a96b1e1a7916`; table-title gesture and canvas event routing are in `table_node.rs` blob `a301c4f08d2af6874eecfa982bb27f2ab01f0c7d` and `schema_diagram_view.rs` blob `064a466d53d511b49a31428ec8c1e22c90aebbe1`; layout drag behavior is in `node_drag.rs` blob `e02f9ad3614825dda8991a0bf7037073a21485a9` (exact sources in `VERIFICATION.md`).
- Added title-only left-drag to reposition nodes in the active workbench session. Position keys include the focused diagram and table identity, so one relationship view does not alter another; locations are bounded to the canvas and FK connectors use the moved coordinates. `View rows` remains a separate left-click button.
- UX decision: drag the table name area as a clear target and avoid initiating node drag from the row-preview action. A tooltip describes node rearrangement and the existing pan gestures.
- Check, Clippy, release build, rustfmt and scoped clean-code scan passed. No tests or runtime/visual interaction evidence were collected. Persisting layout across app reopen, runtime gesture verification and large-schema search/selection remain open.

## F30 — GPUI ER layout was session-only (P2, metadata persistence implemented; runtime pending)

- Source blobs: `migration.rs` `d201903a3c50a271fb5e91849120186a10b8ead5`; `store.rs` `42df4a4c676f1be75ef65b43c6d517274e8558f2`; `schema_diagram_layout_api.rs` `dbcaf337dd484502432bb58505d363b80ec199b1`; `schema_diagram_layout_worker.rs` `9264b69f41ad5cf7bdb3017c6d444303c04b2b88`; GPUI persistence `persistence.rs` `b69c6781c228db315affacebd6ddda5c1dda5d0b`; node state `node_drag.rs` `dcebf8d171028512562f4e3224687cdfc0c81f6b` (full source/line evidence in `VERIFICATION.md`).
- Added metadata migration v6 and a dedicated runtime API/worker path to save and load per-focus node positions. SQL values are parameterized; the API validates connection IDs, table names and finite coordinates. UI ignores stale load responses, clamps restored coordinates and reports save/load errors.
- UX decision: keep layouts isolated by connection, schema and focused table; surface “Saving layout…” and errors on the diagram. Starting a drag cancels a pending load so an asynchronous response cannot overwrite a user's move.
- The legacy egui application keeps `ErLayoutSnapshot` under `dbpro.native.er-layouts-v1`; GPUI uses a new SQLite metadata table and does not import that global-layout format. Resolve compatibility before final UI cutover.
- `cargo +stable check`, Clippy, release build, targeted nightly rustfmt, diff clean-code ratchet and `git diff --check` passed. No tests or runtime pointer/reopen evidence were collected; migration, SQLite/PostgreSQL provider matrix and visual states remain pending.

## F31 — Schema directory needed table discovery (P2, search implemented; large-schema validation pending)

- Source blobs: workbench state `query_workbench.rs` `47e9d603a81f26019e16d068766127990637b9ed`; directory filtering/count/empty states `schema_overview_view.rs` `0f370d6378f36fd6ee40171d7254d181d7470a9b`; isolated search control and matcher `schema_overview_view/table_search.rs` `b35b3dfa1d2431c42b96a77e65c5ed510d610ff9` (anchors and runtime capture in `VERIFICATION.md`).
- Added a schema/table substring filter, visible match count, Clear action and explicit no-match state before the existing virtualized list. Search UI is kept in a dedicated short module.
- UX decision: put discovery in the directory where table selection already lives; keep the query header focused on query work and preserve virtualization.
- Package check, Clippy, release build, targeted rustfmt, clean-code diff-ratchet and `git diff --check` passed at the implementation checkpoint. SQLite fixture runtime showed the two invoice matches out of four tables in Light mode at 1280×800. No tests run.
- P2 remains: validate behavior and selection on a genuinely large schema; required Dark/size/state visual matrix is incomplete. The no-match/Clear/diagram attempts produced black captures after the app window exited; they are explicitly excluded as evidence.

## F32 — Legacy event router missed GPUI ER persistence events (resolved)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact working-tree source blob: `crates/app/src/runtime/event_router.rs` `dd5655b4f38a3ef1541205f7267be3688b66fcc3`.
- Evidence: `cargo +stable check --workspace --locked` initially failed with E0004 for `UiEvent::SchemaDiagramLayoutLoaded` and `UiEvent::SchemaDiagramLayoutSaved` in `DbProApp::apply_runtime_event`.
- Cause and fix: GPUI added protocol events for its ER layout persistence, while the still-supported egui router matched the shared enum exhaustively. Added an explicit documented no-op arm because only the GPUI workbench consumes these events; legacy event handling stays exhaustive.
- Verification: workspace `cargo check --locked`, workspace Clippy with all targets and `-D warnings`, targeted rustfmt and scoped clean-code scan passed. No tests run.

## F33 — Criterion 0.8 deprecated its black_box re-export (resolved)

- Source blobs: workspace dependency `Cargo.toml` `a702278b81b565f225dcca1972681c39c8b1a461`; benchmark sources are recorded in `VERIFICATION.md`.
- Evidence: the first `cargo check --workspace --all-targets --locked` after Criterion 0.8.2 upgrade compiled but emitted deprecation warnings for `criterion::black_box` in both benchmarks.
- Fix: import `std::hint::black_box` in each benchmark; do not add a compatibility wrapper.
- Verification: all-target workspace check and Clippy with `-D warnings` pass; no benchmarks or tests run.

## F34 — Rand 0.10 changed the encryption RNG API (resolved)

- Source blobs: workspace dependency `Cargo.toml` `6e5cf71c2421a58b0389da45e7f6e162456fa3ee`; nonce path `crates/infrastructure/src/secret/encryption.rs` `37c24047bbd9abbb4a0f51edeeeeafcd5ed237f1`.
- Evidence: after upgrading the direct dependency, compilation identified `rand::RngCore` and `thread_rng()` as removed from Rand 0.10.
- Fix: use the OS-backed `SysRng` and propagate its fallible fill error as an encryption error.
- Verification: workspace all-target check and Clippy with `-D warnings` pass. No tests run; `oracle-rs 0.1.7` still has its own transitive Rand 0.8.8 requirement.

## F35 — Oracle schema selector used PostgreSQL-only defaults (implementation; runtime pending)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs are recorded in `VERIFICATION.md`.
- Evidence: GPUI query schema selection was limited to PostgreSQL, and Oracle introspection only returned `CURRENT_SCHEMA`; Oracle query execution did not consume the existing task-local selected-schema context.
- Change: expose accessible owners reported by `ALL_TABLES`, put `CURRENT_SCHEMA` first, support Oracle in the existing GPUI Kit searchable selector, apply quoted `ALTER SESSION SET CURRENT_SCHEMA` per query, and restore the login-time schema after query success/error/timeout. Query execution/mapping, schema introspection and session state live in three focused Oracle modules; the connection serializes schema changes and retries the default if restore previously failed.
- Safety: `ALTER SESSION SET CURRENT_SCHEMA` changes name resolution only and grants no additional object privileges ([Oracle SQL Language Reference](https://docs.oracle.com/en/database/oracle/oracle-database/19/sqlrf/ALTER-SESSION.html)). At this F35 checkpoint Oracle DDL, writes, and transaction capability flags remained disabled; F50 later enables only scalar row CRUD with a single-column primary key and keeps schema DDL/explicit transactions gated.
- UX: schema selector label, loading/error states, and GPUI Kit Select are reused. Legacy query UI shows “Using connection default.” until Oracle introspection supplies schemas, avoiding a false `public` schema.
- Verification: affected-package `cargo check --locked` and all-target Clippy with `-D warnings` passed; scoped rustfmt, `git diff --check` and clean-code scan (`--fail-on error`, 98/100) passed. Two scanner warnings remain in existing query-context/capability functions. No tests run. Oracle runtime behavior and Oracle-specific screenshots remain pending; feature lifecycle stays `IMPLEMENTING`.

## F36 — Tiberius 0.13 changed default timeout and TLS behavior (compile verified; SQL Server runtime pending)

- Source date: 2026-12-03. Upstream marks Tiberius 0.13.0 as the latest release; its MSRV is Rust 1.88, compatible with workspace Rust 1.100.1 ([release notes](https://github.com/tiberius-rs/tiberius/releases)).
- Source blobs: workspace `Cargo.toml` `2151b69a2bcbfbd4c2c4980a50d18effb7fde2f4`; `Cargo.lock` `c472b2ee2691057a7881a6f8eb7466b1ba51b713`; SQL Server connector `crates/infrastructure/src/sqlserver/connector.rs` `f779aee6f6b13b258d17905ad5749d18cea2e75b`.
- Evidence: the previous manifest constrained Tiberius to 0.12; the connector already applies a 10-second TCP/login deadline and wraps statements with configured timeout plus kill-and-reconnect recovery.
- Change: upgrade to 0.13.0 with existing `tds73` and `rustls` features. Explicitly set Tiberius handshake/command timeouts to `None`, so its new 15s/30s internal defaults cannot produce a driver-level timeout before existing connection/query handlers recover or rotate the SQL Server session. The SQL Server code path remains split into focused connector/query-mapper modules.
- Verification: `cargo +stable check --locked --all-targets -p db-pro-infrastructure` and `cargo +stable clippy --locked --all-targets -p db-pro-infrastructure -- -D warnings` passed; targeted rustfmt and staged/unstaged `git diff --check` passed. No tests or SQL Server runtime checks were executed.
- Remaining gates: SQL Server login, queries, streamed results, timeout recovery, cancellation, transactions, TLS modes, and runtime screenshot qualification need independent verification after this driver upgrade.

## F37 — Connections navigation discarded active query state (fixed; lifecycle/provider gates pending)

- Evidence: `MigrationShell` previously stored a single optional `QueryWorkbench`; navigating to Connections set it to `None`, and opening another connection replaced it. Both paths dropped the editor and result state without a confirmation.
- Failure scenario: a user runs a query, opens Connections to inspect or open another database, and loses the query and result when returning or switching connections.
- Severity/scope: P2 data-loss UX in the in-memory workspace; one workspace per open connection and a GPUI Kit connection `TabBar` address the navigation path.
- Provider impact: workspace selection is provider-neutral; runtime smoke used two isolated SQLite connections. PostgreSQL and Oracle query-session behavior remains unverified by this slice.
- Runtime boundary: query text/result retention across navigation and connection switching passed in an isolated SQLite runtime. Follow-on F38 verifies close/disconnect; restart persistence, loading/error states, and PostgreSQL/Oracle remain open.

## F38 — Connection workspace had no safe close lifecycle (implemented; provider qualification pending)

- Evidence: the GPUI connection workspace stayed in memory and its database session stayed connected until app exit; the lower runtime protocol already provided an awaited `Disconnect` command and completion/failure events.
- Failure scenario: users opening several databases could not release a session explicitly; adding a direct close action without guards could interrupt SQL, an open transaction, a table mutation, or silently discard edits.
- Severity/scope: P2 lifecycle and resource-management gap. Add an explicit Close connection action that calls the existing runtime disconnect path, confirms dirty SQL/in-progress or staged table edits, and blocks while SQL, transactions, schema/table requests, or uncertain table mutation outcomes are active.
- UX: place Close connection beside the connection tabs; inline confirmation names the connection and offers Disconnect and discard / Keep workspace. A pending disconnect hides that workbench until the runtime confirms completion.
- Runtime boundary: isolated SQLite verified clean close returns to Connections, reconnect starts a fresh provider connection, Keep workspace retains modified SQL, Discard closes only after confirmation, and BEGIN prevents close with a commit/rollback message. PostgreSQL/Oracle and other UI states remain pending.

## F39 — Selecting a table cell reentered the GPUI workbench update (fixed; provider qualification pending)

- Baseline HEAD: `54a6705131e90b311411f010f832becee91b15f7`; source blob `crates/gpui-app/src/query_workbench/table_data_preview.rs` `730311bf87166e61212287b73ce1771531aa0450`.
- Evidence: opening a SQLite table preview and selecting a cell reproducibly panicked with `cannot update db_pro_gpui::query_workbench::QueryWorkbench while it is already being updated`.
- Failure path: `TableState` synchronously emitted selection/double-click events while `QueryWorkbench` was being updated; the subscriber immediately called `workbench.update(...)`, causing a reentrant GPUI entity update.
- Severity/scope: P1 because ordinary cell selection terminated the app. Defer the parent workbench update with `cx.defer(...)` for both selection and double-click events, then create the editor on the next render.
- Verification: isolated SQLite UI runtime confirmed selected state, editor open, staging, apply, discard, and rollback after an external conflicting row deletion. Direct DB reads confirmed apply/discard state; the conflict scenario left the first staged mutation unapplied. Check, Clippy, binary build, rustfmt, diff checks, and scoped clean-code scan passed; no tests were added or run.
- Provider/UI limits: PostgreSQL and Oracle edit behavior, unknown-outcome recovery, binary-cell edit runtime, and loading/empty visual states remain pending. Editor fit was inspected in Light and Dark at 1280×800, 1440×900, and 1920×1080. The blank-row visual issue was fixed later in F41.

## F40 — SQLite uppercase BLOB types opened the scalar editor (fixed; provider qualification pending)

- Source blobs: `table_data_edit.rs` `65e51599789f0c7568829a7cbb944e3e0c906cfc`; `table_data_edit/values.rs` `3907c20a81beaa9dfa5a726e9741561428de04fc`; `table_data_edit_view.rs` `676359ed668fb523ecec0fea8075c459539e2bec`; `table_data_edit_view/actions.rs` `1477123fd1b91be9a4431a3d298d55c277375281`; `table_data_edit_view/binary_editor.rs` `5fe2e6d799aecdbcf69ea4d43f6fcccf6696d317`.
- Evidence: SQLite introspection returned declared type `BLOB`, while `is_binary_type` matched lowercase strings only. The runtime therefore opened a one-line `Input` instead of the intended multiline GPUI Kit `Textarea`.
- Fix: normalize the type name before checking binary aliases; place the binary editor, format guidance and stage/NULL/cancel actions in a vertical layout module, leaving scalar editing compact. This also keeps the field tall when the parent editor contains buttons.
- Severity/scope: P2 editing usability; binary text remained subject to the existing hex parser and staged write path. No database safety rules changed.
- Verification: isolated SQLite runtime opened the multiline editor for uppercase `BLOB`; input on two lines (`a1b2`, `c3d4`) applied as `A1B2C3D4` in SQLite. Later staged `deadbeef` and `cafebabe` values were discarded and persisted bytes remained unchanged. Package check, Clippy, binary build, rustfmt and screenshot review passed; no tests were added or run.
- UX: Light/Dark editor screenshots were inspected at 1280×800, 1440×900 and 1920×1080. At this checkpoint the table still showed placeholder-looking filler rows; F41 records the subsequent fix.
- Provider limits: PostgreSQL `bytea` and Oracle `RAW`/LOB edit behavior, binary error/limit states, and unknown mutation outcome recovery remain pending.

## F41 — Striped table preview rendered filler rows as empty records (fixed; provider qualification pending)

- Baseline HEAD: `54a6705131e90b311411f010f832becee91b15f7`; app source blobs: `table_data_preview_view.rs` `70ca2aa69ed58e99415221491732013c1fe3f92f`, `table_data_table.rs` `89518fd5f0d125da336275c8b0f447b8432a8d7a`.
- Dependency evidence: locked `gpui-component 0.12.0` (`Cargo.lock` blob `9c2eed910ee3a1cd87ee017015c7887216e538fe`); its table implementation blob `496ca52a94b7f0d8f3158d0fda222024db78b241` adds filler rows when `DataTable::stripe(true)` is enabled. `TableDataRows::render_td` returns empty text for indices beyond the actual result rows, so those fillers appeared as extra blank records.
- Severity/scope: P2 misleading table-preview presentation. Disable striping only for this preview; actual rows, sorting, cell selection and the returned row count remain unchanged.
- Verification: SQLite two-row runtime fixture showed exactly two bordered data rows and no repeated blank-row separators in the remaining table area. Cell selection still opened its edit action. Light/Dark was visually reviewed at 1280×800, 1440×900 and 1920×1080. Package check, Clippy, build, rustfmt and scoped clean-code scan passed; no tests were added or run.
- Limits: runtime used SQLite only. Loading/error/empty and larger result pages were not recaptured in this slice; the shared table component remains GPUI Kit `DataTable`.

## F42 — SQLite connection form lacked a native file picker (implemented; dialog runtime pending)

- Scope: add an asynchronous “Browse…” action beside the SQLite database path while retaining manual path entry; do not change connection persistence or provider behavior.
- UX decision: keep the action inline with the path field, explain that an existing file can be selected or a new path typed, and avoid an extension filter because SQLite database filenames are not restricted to one suffix. The field and helper use the existing GPUI Kit input/button components and theme token.
- Error behavior: cancelling the dialog leaves the current path unchanged; a selected path that cannot be represented as UTF-8 reports a field error instead of silently coercing it.
- Visual evidence: SQLite form inspected in Light/Dark at 1280×800, 1440×900 and 1920×1080. The field, Browse action and helper stay grouped at each size; the large viewport leaves deliberate whitespace around the centered form.
- Limits: Xvfb screenshots show the form, but clicking Browse did not produce a native dialog in this environment because no file-dialog portal/backend was available. File selection, cancellation and platform-native behavior remain pending. PostgreSQL and Oracle were not changed.

## F43 — GPUI did not read the legacy egui ER node positions (implemented; legacy viewport explicitly dispositioned)

- Evidence: native eframe stores a RON `HashMap<String, String>` in `DB Pro/app.ron`; the `dbpro.native.er-layouts-v1` value is JSON keyed by connection ID, with node positions keyed by `schema.table`. GPUI reads/writes per-focus positions in metadata SQLite and previously ignored the eframe file.
- Severity/scope: P2 state compatibility before UI cutover. Import only the legacy node positions into metadata settings; keep existing per-focus GPUI layouts higher priority. No eframe dependency is added to the GPUI binary.
- UX decision: apply saved positions only to nodes in the current schema summary; keep the neighborhood bounded and let GPUI's existing layout fill nodes that have no legacy position. This retains recognizable table placement without importing a connection-wide canvas viewport into a different focused view.
- Runtime evidence: isolated `app.ron` fixture imported one connection snapshot, its positions appeared in the SQLite ER neighborhood, and an existing per-focus layout overrode the legacy fallback. Light/Dark screenshots inspected at 1280×800, 1440×900 and 1920×1080.
- Limits: legacy zoom/pan are intentionally not transferred because the GPUI per-focus neighborhood has different viewport semantics. Windows/macOS path resolution was source-checked only; PostgreSQL/Oracle ER runtime and other migration gates remain open.

## F44 — Oracle schema browsing omitted foreign-key metadata (P2, source slice implemented; runtime pending)

- Source evidence: at baseline `54a6705131e90b311411f010f832becee91b15f7`, Oracle introspection populated schemas, tables, columns and primary keys but left `IntrospectResult.foreign_keys` empty. The GPUI schema relation list and neighborhood graph already consume the protocol's foreign-key summaries.
- Added a focused Oracle catalog module joining child and referenced constraints with their ordered columns. It limits child constraints to `CURRENT_SCHEMA`; the query returns FK column pairs in catalog `POSITION` order.
- UX decision: keep the existing compact relation list and focused ER neighborhood; no new Oracle-only controls or duplicate UI were introduced. Oracle foreign-key DDL remains capability-disabled.
- `cargo +stable check --locked --all-targets -p db-pro-infrastructure`, Clippy `-D warnings`, targeted rustfmt and scoped clean-code scan pass. No tests were added or run; an Oracle connection/runtime was not available for this slice.
- At the F44 checkpoint, cross-schema referenced tables could appear in the relation list without a graph node. F45 extends catalog reads to all visible owners; Oracle runtime and visual proof remain pending.

## F45 — Oracle schema overview omitted accessible owners (P2, source slice implemented; runtime pending)

- Source evidence: Oracle listed owners through `ALL_TABLES`, but tables, columns, primary keys and FK summaries were restricted to `CURRENT_SCHEMA`. GPUI already presents schema-qualified rows, searches schema and table names, virtualizes the directory and sends schema/table to row preview.
- Changed Oracle catalog reads to include every owner visible through `ALL_TABLES`; ordering and FK grouping include owner so duplicate table/constraint names stay separate. Updated the empty state to “No accessible tables found.” No grants, query permissions or DML capabilities changed.
- UX decision: keep one searchable virtualized directory with visible `owner.table` identity and existing View rows/Diagram actions; no redundant schema dropdown. This also makes accessible cross-schema FK targets available to the existing bounded graph.
- `oracle-rs` is still the latest published `0.1.7` according to `cargo +stable info oracle-rs` (`rust-version: 1.70`); no package change was needed for this slice.
- Stable infrastructure/GPUI check, Clippy, debug/release builds, targeted rustfmt and scoped clean-code scan pass. Empty-state UX was centered and inspected with a SQLite fixture in Light/Dark at 1280×800, 1440×900 and 1920×1080. The first XTest harness segfaulted because its `ctypes` signatures were missing; the fixed harness kept the app alive and captured all six states. No tests added/run.
- Remaining: validate owner/catalog coverage on Oracle, including duplicate table names and cross-schema composite FKs; inspect normal/loading/error states on the provider matrix.

## F46 — Transitional egui dependencies lagged current releases (P2, compatibility slice implemented; macOS cross-target pending)

- `eframe`/`egui` were pinned to 0.36.2, `egui_kittest` to 0.37.0, and the macOS menu dependency `muda` to 0.20.0. Registry checks on 2026-12-03 report egui family 0.38.0, `muda` 0.22.1, GPUI Kit 0.12.0 and stable Rust 1.100.1 as current.
- Updated the manifests and lockfile. Compatibility updates use egui 0.38 accessibility roles, `Id::unique`/`Ui::scope_id`, `TreeInfo`, explicit mouse-wheel source, revised visuals/scroll accessors, and `ScreenshotCallback`; `muda` callback now uses its `Arc<dyn Fn + Send + Sync>` API. The capture test fixture is in a sibling `tests/` file.
- UX review: no layout changes were intended. Runtime captures of the existing Welcome screen were inspected in Light/Dark at 1280×800, 1440×900 and 1920×1080; hierarchy, card wrapping, theme contrast and alignment remained usable. This is legacy-egui visual evidence, not GPUI migration acceptance.
- `muda` now resolves to 0.22.1 in `Cargo.lock`; `cargo info muda@0.22.1` reports `rust-version: 1.92`. Its crate compiles with Rust 1.100.1 for `x86_64-apple-darwin` with the same no-default-features choice as the app. The full app cross-check could not pass the host C compiler to `ring` (`cc` rejects Apple `-arch` and minimum-version flags); no Apple SDK/C toolchain is installed.
- `cargo +stable update --dry-run --verbose` reports zero compatible upgrades; only `generic-array` 0.14.9 is newer, while upstream `crypto-common` consumers constrain the graph to 0.14.7 (see F20). GPUI Kit 0.12.0 has no newer registry release at this checkpoint.
- Linux native-app check/Clippy and standalone `muda` macOS-target check pass. Earlier workspace check/Clippy, capture-feature check/Clippy, native capture release build, GPUI release build, targeted rustfmt and clean-code diff-ratchet pass. Native app's complete Apple target integration remains unverified; no tests were run for this package update.

## F47 — Table preview hid metadata already loaded for editing (P2, UI slice implemented; provider qualification pending)

- Evidence at baseline `8fb95b86d2c50594e819d83ddfe0860ffecc2bd2`: `TableDataPreview` loaded `UiTableInfo` for edit eligibility, but the table preview exposed only rows and edit controls; index/constraint/relationship metadata was not visible to users.
- Failure scenario: a user inspecting an unfamiliar table had to leave the preview and use another workflow to discover its columns, indexes, keys and constraints, despite the metadata already being available.
- Scope: add a collapsed-by-default `Structure` disclosure, with a bounded scroll area and explicit metadata loading/error/empty fallbacks; preserve the existing data grid as the primary surface.
- Severity: P2 usability gap; no database mutation or provider capability changed.
- Evidence: SQLite fixture captures cover normal, empty and row-query-error states; Light/Dark normal captures at 1280×800, 1440×900 and 1920×1080. PostgreSQL/Oracle runtime and a table-info loading/error capture remain pending.


## F48 — Oracle query results silently stopped at 100 rows (P1, fixed locally; upstream release pending)

- Exact source baseline: HEAD `8fb95b86d2c50594e819d83ddfe0860ffecc2bd2`; unchanged adapter source blob `crates/infrastructure/src/oracle/query.rs:60-75` `3bd010d9e1698ec55591b1f59caf246affa9837d` continues only while the dependency reports `has_more_rows`.
- Reproduction: a live `SELECT LEVEL AS N FROM DUAL CONNECT BY LEVEL <= 250` returns exactly 100 rows through `oracle-rs 0.1.7`; calling the library's `fetch_more` on the returned cursor gives no additional rows. The same behavior was reproduced through the DB Pro adapter and directly against the dependency.
- Severity: P1 provider correctness. Results are silently incomplete whenever an Oracle query produces more rows than the driver's initial prefetch; this affects ordinary user queries and means Oracle query/table-preview qualification is not complete.
- Package evidence: `cargo +stable info oracle-rs` reports published version `0.1.7`; upstream source still sets `has_more_rows` false in `parse_query_response_with_columns`: https://github.com/stiang/oracle-rs and https://raw.githubusercontent.com/stiang/oracle-rs/main/src/connection.rs.
- Local fix: vendor the current published async `oracle-rs 0.1.7` with reviewed protocol corrections from `irodori-table/irodori-extension-oracle` commit `e4bde2100a67d34a2272c66ea68759a24326982b`; `has_more_rows`, fetch framing/sequence, repeated values across batch boundaries, and multi-packet responses are corrected. DB Pro now passes the preceding row to `fetch_more_after` and closes a cursor when the app row cap ends iteration. See `vendor/oracle-rs/PATCHES.md`.
- Verification: vendored driver tests 310/310 passed; Oracle live integration passed on 26ai and XE 21c (1/1 each), asserting 250 rows including the repeated value on both sides of row 100/101. The existing 150-column and metadata assertions also pass on 21c.
- Package choice: the newest Oracle-maintained `oracledb 26.0.0-beta.6` was evaluated. Its cursor is synchronous and replacing the existing async driver would change cancellation/timeout behavior; this increment keeps the async contract and patches the latest published `oracle-rs` release. Reassess when upstream publishes a fix or the async/runtime tradeoff can be verified end-to-end.
- Remaining: the local P1 reproduction is fixed on Oracle 26ai and XE 21c; Oracle 19c compatibility and broader query errors, cancellation and row-cap recovery are not yet independently runtime-verified. Overall Oracle qualification remains open.

## F49 — Oracle table Structure omitted index and check metadata (P2, addressed; provider matrix pending)

- Baseline: `8fb95b86d2c50594e819d83ddfe0860ffecc2bd2`; source blobs `schema.rs` `5409e99c60de927dae89988b077a8aa0087f6b54`, `schema_catalog.rs` `9fea54a864309817a26b51e2d7567a969d8211e7`, `schema_indexes.rs` `a6201351a5ebd2b3168bb562b7eee9e0f36a3f24`, `schema_check_constraints.rs` `95f850641b6b7d27a7f9ab5d99327ef1b2e3574f`, `schema_foreign_keys.rs` `d6dfd5c3309a93ab0ae4f0f12cff71a6b867eb8b`.
- Failure scenario: the existing Structure panel displayed no indexes/checks for Oracle because catalog introspection did not populate those protocol fields, making the metadata view incomplete.
- Change: add focused Oracle catalog modules for indexes and checks (`schema_indexes.rs:10-70`, `schema_check_constraints.rs:8-25`); distinguish user indexes from unique-constraint backing indexes, omit PK backing indexes, preserve ordered index columns, and page catalog queries at 100 rows with an explicit product-limit error instead of silently truncating (`schema_catalog.rs:8-45`).
- Error handling: malformed Oracle column ordinals now return a query error instead of silently becoming ordinal `0`; current source blob `schema.rs` is `44d915cee11debe8a27c83858dddac7ad6e83563`.
- UX: the existing collapsed `Structure` disclosure remains the single place for table facts; no provider-specific UI was added. Its bounded scroll area keeps the row grid primary and avoids long schemas taking over the preview.
- Runtime evidence: `cargo +stable test --locked -p db-pro-infrastructure --test oracle_live -- --ignored --nocapture` → 1 passed / 0 failed / 0 ignored, exit 0, against a disposable Oracle 26ai container. It verifies PK, unique/check constraints, ordered user-index columns and the 150th column across catalog pages. The container was stopped after the run.
- Limits: this proves schema catalog behavior only. Structure metadata and F48's general 250-row fetch path pass on Oracle 26ai and XE 21c; PostgreSQL/Oracle row preview, filtering/sorting/editing and the visual provider matrix remain pending.

## F50 — Concurrent field update can be overwritten by staged table edit (P1, fixed; broader provider qualification open)

- Original baseline: HEAD `8fb95b86d2c50594e819d83ddfe0860ffecc2bd2`; the initial defect reproduction and old source blobs are historical evidence below. Current implementation and blob IDs are in the 2026-12-03 verification entry.
- Failure scenario: stage a cell edit, change that same database field through another SQLite connection, then Apply. The staged value overwrites the intervening update without a conflict.
- Reproduction: isolated SQLite fixture, externally changed row `name` to `external` after staging `alpha staged`; Apply succeeded and the stored value became `alpha staged`. This is runtime evidence for SQLite only.
- Root cause fixed for enabled mutation providers: updates now carry each changed field's original value through UI protocol and adapter to the SQL builder, and compare it together with primary-key identity. A mismatch returns rolled-back `CONFLICT`. JSON and large-object comparisons use provider-specific dialect expressions.
- Verification: SQLite runtime regression and PostgreSQL 18.7 live regression both preserve the external value and return a rolled-back conflict. SQLite JSON and PostgreSQL JSON/JSONB comparison/assignment paths also pass focused tests.
- Resolution (2026-12-03): Oracle scalar single-primary-key row mutations now run in an Oracle transaction; a zero-row optimistic update rolls back the whole batch, statement errors roll back earlier statements, successful batches commit, and query-runner DML commits before returning. The Oracle Free live regression passed using two sessions and confirmed the concurrent external value survives. Composite keys, JSON/LOB edits, schema DDL, and explicit/multi-statement transactions remain capability-disabled; broader GPUI Oracle edit-state qualification remains open separately.
- Coverage: `crates/infrastructure/tests/table_edit_concurrency.rs` covers SQLite; ignored PostgreSQL live regression covers the same-field case; ignored `crates/infrastructure/tests/oracle_transactions.rs` exercises Oracle update conflict, rollback, and commit on a disposable server.

## F51 — Rolled-back row conflict allowed a futile retry (P2, fixed locally)

- Failure scenario: after the backend reports a rolled-back `CONFLICT`, the staged edit remained actionable and the user could repeat Apply without resolving the stale row.
- Change: on a known rolled-back `CONFLICT`, keep Discard available, disable Apply and further cell editing, and explain that the user must discard staged edits and reload live rows. The change is split across the existing focused table-edit modules; no new large module was added.
- Runtime evidence: current release UI on an isolated SQLite fixture deleted the edited row externally, received `CONFLICT`, and displayed the recovery message with Apply disabled and Discard enabled. Screenshot: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-browser/edit-conflict/deleted-row-conflict-1280x800-light.png`.
- Runtime recovery: after the same-field conflict, Discard → Reload displayed the externally written value in an isolated SQLite fixture. Captures are recorded in the 2026-12-03 verification entry.
- Limits: broader loading/empty/error and Light/Dark/viewport matrix remains open. This UX depends on the provider reporting a conflict; see F50 for provider status.

## F52 — Fixed SQL editor height hid the first query result row (P2, fixed locally)

- Failure scenario: at 1280×800 the GPUI query workbench's fixed 200 px SQL editor pushed the result table's first row below the initial viewport after a successful query.
- Root cause: the editor reserved the same vertical space regardless of the window viewport height.
- Change: `crates/gpui-app/src/query_workbench/view.rs` now computes the editor height from the viewport, clamped to 100–200 px, and reserves 20 px less for parameterized queries (80 px minimum). The user can still scroll longer SQL within the editor.
- Runtime evidence: PostgreSQL 18 GPUI query returned `analytics` from `SELECT value FROM schema_probe` with `analytics` selected; first result row is visible at 1280×800, 1440×900 and 1920×1080 in Light/Dark. Empty/error/loading states were captured at all three sizes in Light. Artifacts are in `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-pg-schema/`.
- Verification: locked stable release build and targeted rustfmt/diff checks passed. No tests were added or run.
- Limits: parameter-heavy query layout was not runtime captured; PostgreSQL cancellation/destructive confirmations and Oracle provider UI remain open.

## F53 — Saved Oracle connections lost their password (P1, fixed locally)

- Failure scenario: create/save an Oracle connection with a password, then open it from the saved connection list; the runtime retrieved no database secret and Oracle rejected the empty password with `ORA-01017`.
- Root cause: `ConnectionService::requires_database_secret` excluded Oracle even though `OracleConnector::open` requires the password argument. Evidence: `crates/core/src/application/connection_service.rs:52` blob `2612bf5d2fbb2841678a353c6a07e6c6d2343eab`; Oracle connector blob `fc339d496249d2b51d606d7e1c86026ba067ab67`.
- Change: classify Oracle as secret-backed for create, test and open; add focused regressions in `crates/core/src/application/tests/connection_service_provider_tests.rs` (`26bcb71e3e08cd20f0922f9418cf3070dbbc7190`).
- Runtime evidence: an isolated Oracle 26ai saved connection opened from GPUI after the fix; runtime logs confirm the connection completed and schema introspection returned 52 tables. Screenshots and fixture details are in `VERIFICATION.md`.
- Limits: the fixture connection was seeded through the same repository/secret-store APIs; the interactive connection form's create/save flow was not driven. SQLite and PostgreSQL connection paths were not runtime-retested in this slice.

## F54 — Oracle table preview and text filtering emitted unsupported SQL (P1, fixed locally)

- Failure scenario: GPUI table preview generated `LIMIT ... OFFSET ...`, producing `ORA-03048`; after pagination was adapted, a Contains filter still generated `CAST(... AS TEXT)`, producing `ORA-00902`.
- Root cause: OracleDialect inherited generic pagination and text matching from `SqlDialect`. The preview's positional bind vector also needed offset-before-limit ordering to match Oracle's SQL clause order. Evidence: `crates/core/src/application/sql_builder/read.rs:35` blob `1532b08e723fc1452cb8990c227cb2b466257a66`; `crates/core/src/ports/dialect.rs:7` blob `e1c43144b82d998fa572142078929248d1a6481e`; `crates/infrastructure/src/oracle/connector.rs:27` blob `fc339d496249d2b51d606d7e1c86026ba067ab67`; Oracle dialect test blob `aa8e67a014a7cddfd7a852a7571c73379a5135f4`.
- Change: use Oracle `OFFSET … ROWS FETCH NEXT … ROWS ONLY`, order positional values as `[offset, limit]`, and compare text via `TO_CHAR`. The shared default preserves other provider bind ordering.
- Runtime evidence: Oracle 26ai GPUI preview returned rows 1–3/3; `LABEL contains amm` returned `gamma`; Clear restored all rows; descending ID sort returned 3, 2, 1. Captures are under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-connection/`.
- UX review: the active filter is shown with the row count and Clear stays beside Apply; the previously contradictory "no rows" state is gone. The Oracle picker currently mixes the selected owner with many visible `SYS` tables (52 tables in this fixture); consider a selected-owner default with an explicit all-visible-schemas scope. This P2 is a follow-up recommendation, not changed here.
- Limits: runtime evidence covers Oracle 26ai at 1280×800 Light only. Oracle 19c, PostgreSQL, empty/error/loading, other viewports/themes, Oracle preview edit and full provider matrix remain open.
- Validation note: the full infrastructure library suite also has three failures in unchanged MySQL/SQLite tests; the two SQLite interruption failures reproduce individually. They are outside this patch, but were not compared against the committed baseline and are therefore not claimed as inherited.

## F55 — Oracle query runner reported zero rows for successful DML (P2, fixed locally)

- Failure scenario: Oracle `UPDATE` with a bound parameter committed one row, but `QueryResult.row_count` was derived only from returned rows, which are empty for DML; the GPUI result therefore reported zero affected rows.
- Root cause: `oracle-rs::QueryResult` exposes DML count as `rows_affected`, while `crates/infrastructure/src/oracle/query.rs::map_result` ignored it.
- Change: map `rows_affected` when Oracle returns no result columns; keep SELECT row counts based on returned rows. A separate unit test covers the DML shape.
- Runtime evidence: Oracle 26ai GPUI `UPDATE param_fixture SET label = :value WHERE id = 1` with `after` completed; query history stored `row_count=1`, and an independent SQLPlus session read back `after`.
- Limits: empty-string and parameter-error behavior are not runtime-verified here; PostgreSQL parameter runtime remains open.

## F56 — GPUI ER neighborhood was left-weighted and its FK edge was too faint (P2, fixed locally)
- Evidence: the initial 1920×1080 captures left the two-node map on the left half of the viewport; `theme.border` with a 1.5 px stroke made the FK edge hard to distinguish. Source at the final local snapshot: `schema_diagram_view.rs` blob `774d24b2deb03a181b6ea5a9a3a948ec2ace7176`, `schema_diagram_view/layout.rs` `46a15579c253fb6e7a7555f9bd6db1c0a5a01d8a`, and `schema_diagram_view/edges.rs` `8d663d06b9e4ef2bdc1f36acb90b343ae9347189`.
- Change: center the node bounds inside the virtual canvas, center that canvas when the viewport has spare width, and draw FK edges with the theme link token at 2 px.
- Runtime evidence: final source inspected in Light/Dark at 1280×800, 1440×900 and 1920×1080 on the SQLite parent/child fixture. Captures are under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-er-layout/`.
- Limits: Oracle ER runtime remains pending. The large SQLite schema persistence matrix is still Light 1280×800 only.

## F57 — GPUI ER arrow direction could disappear after moving a node (P2, fixed locally)
- Failure scenario: after dragging the focused table to the right and down, the old vertical-only edge path entered the target node from an unsuitable side; the arrowhead was hidden under the node card.
- Root cause: `edges.rs` always selected top/bottom anchors, regardless of the nodes' relative positions; final source blob `8d663d06b9e4ef2bdc1f36acb90b343ae9347189`.
- Change: choose horizontal or vertical node-edge anchors based on the dominant center-to-center axis while preserving source-to-target direction.
- Runtime evidence: dragged the focused node by 96×80 px on the isolated SQLite fixture, restarted GPUI, and confirmed both restored position and visible arrow to the parent. The dragged and reopened Dark 1920×1080 captures are in `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-er-layout/`.
- Limits: overlap avoidance for manually stacked nodes and Oracle provider rendering are not covered by this fix.

## Table copy "Replace" loses target-only data (2026-12-04, P1, open)

`copy_tables` (`crates/core/src/application/table_copy.rs`) replaces a conflicting row with DELETE then INSERT of the source columns only. Observed on PostgreSQL 18: a `numeric` column that existed only in the target became NULL after "Replace existing". `ON DELETE CASCADE` children would also be removed (from the SQL shape; not reproduced). The egui app uses the same core function. GPUI now warns in the confirmation card; changing the core behaviour (for example to UPDATE) is a product decision.

## Routine debug probe fails for ordinary roles (2026-12-04, P2, open)

The core probe reads `shared_preload_libraries`, which PostgreSQL 18 refuses without `pg_read_all_settings`, so a normal role sees "Probe failed" with the server message instead of an extension state.
