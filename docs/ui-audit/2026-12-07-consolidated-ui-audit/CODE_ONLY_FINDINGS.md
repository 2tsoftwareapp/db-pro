# DB Pro UI audit — code-only findings

- Date: 2026-12-07
- Repository: `/data/dev/work/db-pro`
- SHA reviewed: `cdc8afa67cd02ae700493b39c30f18fd112f332f`
- Scope: incremental code-only UI audit from startup Welcome through selected connection, query, table, settings, monitoring, schema, palette and tools surfaces.
- Validation limit: source inspection only; no runtime UI or screenshot verification was performed.

## Confirmed from code

### P2 — Bulk close confirmation button displays a doubled ampersand

`crates/app/src/query_workbench/query_dialogs_view.rs:82-90` passes the literal `Discard && Close` to `AlertDialog::confirm_label`; the shared dialog forwards that string directly to `Button::text` (`crates/ui/src/components/alert/ui.rs:283-286`). The confirmation button therefore displays two ampersands in its label. Code-derived copy defect; runtime rendering was not checked.

### P2 — Query Context Picker shows a blank connection section when no connections exist

`crates/app/src/query_workbench/query_view.rs:246-257` passes the catalog connections directly to the picker. When that list is empty, `query_context_picker_view.rs:75-84` allocates a one-row-height connection region but its loop paints no empty-state message or action. The disconnected context chip still opens the picker (`query_context_view.rs:63-70,230-239`), so users see a blank section where they expect a connection choice. Code-derived empty-state defect; runtime rendering was not checked.

### P2 — Long SQL diagnostic messages overflow the editor hover tooltip

`crates/ui/src/editor/renderer.rs:869-887` renders diagnostic severity, optional code, and the full message in one `ui.horizontal` row inside an egui tooltip. The message has no wrap, truncation, or scroll treatment, so long server/parser diagnostics can extend beyond the tooltip viewport and become difficult to read. Code-derived text-layout risk; runtime tooltip placement was not checked.

### P2 — Routine Debug card repeats its title inside the alert

`crates/app/src/schema/routine_debug_status_view.rs:128,135-141` renders the same localized `routine.debug_title` as the card section label and the Alert title, with the status badge between them. The shared Alert component renders its title (`crates/ui/src/components/alert/ui.rs:109-118`), so the card visibly repeats “Khả năng gỡ lỗi” and adds redundant heading weight. Code-derived visual clutter; runtime rendering was not checked.

### P2 — SQL previews use byte thresholds with character-based truncation

`crates/app/src/monitoring/monitoring_sessions_view.rs:172-177`, `monitoring_workload_view.rs:172-177`, and `crates/app/src/tools/audit_surface_view.rs:166-171` compare SQL `String::len()` (UTF-8 bytes) with 120/160, then take 119/159 Unicode characters before adding an ellipsis. Multibyte SQL text can therefore show an ellipsis without omitting any characters, or truncate substantially earlier than the displayed threshold suggests. Code-derived preview inconsistency; runtime rendering was not checked.

### P2 — Audit event metadata can crowd status markers out of the row

`crates/app/src/tools/audit_surface_view.rs:138-163` paints timestamp, severity, username and database in one non-wrapping horizontal row before optional “redacted” and bookmark markers. These values are dynamic (`crates/core/src/domain/audit.rs:52-60`); the row has no truncation, hover details or compact layout, so long identity metadata can leave the trailing markers outside the visible row at narrower workspace widths. Code-derived layout risk; runtime rendering was not checked.

### P2 — Audit export preview silently omits content after 400 characters

`crates/app/src/tools/audit_surface_view.rs:118-126` displays only `preview.chars().take(400)` without an ellipsis or “preview truncated” label. The preview is the full CSV produced by `AuditService::export_selected` (`crates/app/src/tools/audit_state.rs:39-55`), while the adjacent warning only discusses sensitive SQL (`crates/core/src/domain/audit.rs:558`); larger exports therefore look like they end at the visible snippet. Code-derived preview clarity issue; runtime rendering was not checked.

### P2 — Event Triggers surface stays in English in the Vietnamese UI

`crates/app/src/tools/event_trigger_surface_view.rs:54-74,120-224,232-341` hardcodes the screen heading, PostgreSQL guidance, action labels, form prompts, and preview/confirmation dialog copy. No `event_trigger` locale keys exist in `crates/ui/locales/vi.yml`, so this Tools surface remains English when the app locale is Vietnamese. Source-derived localization defect; runtime locale rendering was not checked.

### P2 — FDW surface stays in English in the Vietnamese UI

`crates/app/src/tools/fdw_surface_view.rs:56-76,194-245,248-347` hardcodes the section heading, PostgreSQL-only guidance, inventory action, form prompts, and preview/create/drop dialog copy. No FDW locale keys exist in `crates/ui/locales/vi.yml`, so the Foreign Data screen remains English when the app locale is Vietnamese. Source-derived localization defect; runtime locale rendering was not checked.

### P2 — Maintenance form guidance and labels stay in English

`crates/app/src/tools/maintenance_activity_view.rs:10-37` hardcodes the section heading, safety guidance, Schema/Table labels, and partial-target validation message. There are no Maintenance locale keys in `crates/ui/locales/vi.yml`, so these parts remain English in the Vietnamese UI. SQL action names remain technical command labels. Source-derived localization defect; runtime locale rendering was not checked.

### P2 — PostgreSQL Settings result count ignores the active filter

`crates/app/src/tools/pg_settings_surface_view.rs:85-99` filters settings and caps the matching list at 60, but calls `shown_total_hint(settings.len(), snapshot.settings.len())` with the unfiltered snapshot total. When the filter matches fewer rows than the full snapshot, the “shown of total” hint overstates the number of filtered results and makes the list cap unclear. Code-derived count-display defect; runtime rendering was not checked.

### P2 — PostgreSQL Settings labels stay in English in the Vietnamese UI

`crates/app/src/tools/pg_settings_surface_view.rs:36-67,117-184,198-286` hardcodes the section heading, PostgreSQL guidance, filter prompt, setting badges/actions, edit form and ALTER SYSTEM dialog copy. No pg_settings locale keys exist in `crates/ui/locales/vi.yml`, so this Tools surface remains English when the app locale is Vietnamese. Source-derived localization defect; runtime locale rendering was not checked.

### P2 — Logical Replication surface stays in English in the Vietnamese UI

`crates/app/src/tools/replication_surface_view.rs:54-76,83-241,250-375` hardcodes the heading, PostgreSQL guidance, inventory labels/actions, publication form, and preview/create/drop confirmation copy. No replication locale keys exist in `crates/ui/locales/vi.yml`, so this Tools surface remains English when the app locale is Vietnamese. Source-derived localization defect; runtime locale rendering was not checked.

### P2 — Saved Tasks allows a task name to push its kind label out of the row

`crates/app/src/tools/saved_tasks_surface_view.rs:202-205` renders the full task name and kind label in one non-wrapping horizontal row. `SavedTaskStore::upsert` only rejects an empty name (`crates/core/src/domain/saved_task.rs:286-290`); it imposes no display-length limit, and the UI adds no truncation or hover text. A long saved name can crowd the task kind label out of the card header. Code-derived layout risk; runtime rendering was not checked.

### P2 — Saved Tasks recent-run messages are cut off without an indicator

`crates/app/src/tools/saved_tasks_surface_view.rs:308-317` displays only the first 80 characters of each recent-run message, without an ellipsis, full-message hover, or detail view. Longer failure or completion messages therefore appear to end early. Code-derived information-display defect; runtime rendering was not checked.

### P2 — Saved Tasks surface stays in English in the Vietnamese UI

`crates/app/src/tools/saved_tasks_surface_view.rs:24-131,135-197,200-318` hardcodes the empty state, scheduler guidance, create/edit labels, task actions, confirmation copy, and recent-run statuses. No saved-task locale keys exist in `crates/ui/locales/vi.yml`, so this Tools surface remains English when the app locale is Vietnamese. Source-derived localization defect; runtime locale rendering was not checked.

### P2 — Transfer Activity guidance and controls stay in English

`crates/app/src/tools/transfer_activity_surface_view.rs:46-140,208-250,251-386,387-601` hardcodes the screen guidance, Backup/Restore and Synthetic Seed headings, masking/copy controls, action labels, and state messages. The view uses no locale lookup, and `crates/ui/locales/vi.yml` has no Transfer Activity locale group, so this surface remains largely English when the app locale is Vietnamese. Source-derived localization defect; runtime locale rendering was not checked.

### P2 — Activity bar tooltips and accessible names remain English

`crates/app/src/shell/activity_bar_view.rs:54-103,140-147` supplies literal English strings for the Explorer, SQL, Tools, AI Copilot and Settings rail tooltips/accessibility labels. These appear when users hover or navigate the activity rail in the Vietnamese UI, but do not use locale keys.

### P2 — Topbar reports every non-SQLite driver as PostgreSQL

`crates/app/src/shell/chrome/shell_topbar_view.rs:250-257` labels the connection as SQLite only when the driver text contains “sqlite”; every other value is shown as “PostgreSQL”. MySQL, SQL Server and Oracle are selectable active drivers (`crates/app/src/connection/config.rs:30-36`), so their topbar badge is wrong.

### P2 — Topbar action labels and Quick Open hint bypass localization

`crates/app/src/shell/chrome/shell_topbar_view.rs:180-228,390-449,451-507` uses hardcoded English tooltips/accessibility labels for navigation, palette, component gallery, assistant and theme actions, and paints “Search commands, tables, schemas...” directly in the Quick Open control. These remain English in the Vietnamese UI.

### P2 — Long schema names can crowd the status bar's right-side controls

`crates/app/src/shell/chrome/shell_statusbar_view.rs:50-66,112-114,124-136` places the identity fields in the same horizontal row as runtime status and right-aligned editor/output controls. Connection name and database have truncation plus hover text, but `schema` is rendered as an unbounded label with neither (`112-114`). A long schema name can consume the row width and crowd the right-side group; if less than 90 pt remains, the runtime-status message is omitted with no indication or tooltip.

### P2 — Tools Hub gives no feedback when a search matches nothing

`crates/app/src/tools/tools_hub_surface_view.rs:43-67` always draws the hub title, description, search input and three category sections, but each card returns early when it does not match the filter (`201-215`). There is no post-filter empty state, so a query with no matches leaves the user with empty categories and no explanation that the filter hid every tool.

### P2 — Keybindings search gives no feedback when there are no matches

`crates/app/src/settings/settings_keybindings_view.rs:56-73` filters the command catalog and then renders only the resulting rows; when the filtered catalog is empty, the scroll area has no empty-state label or clear-search action. A typo or unmatched search therefore leaves a blank list beneath the filter with no explanation.

### P2 — Keybinding edit row has no narrow-width layout fallback

`crates/app/src/settings/settings_keybindings_view.rs:76-92,95-132` places each command title and its shortcut editor plus Save/Cancel actions in a single `ui.horizontal` row. The editor is fixed at 120 pt, and the parent row has neither wrapping nor a compact action layout; at narrow settings-content widths, the command title and edit controls can exceed the row's available width. Runtime rendering was not checked.

### P2 — Query parameter rows can overflow for long placeholder names

`crates/app/src/query_workbench/query_parameters_view.rs:62-83` renders the dynamic parameter name, a fixed 180 pt value input, and the Secret checkbox in a single non-wrapping horizontal row. Long named placeholders can consume the width needed by the input and checkbox, with no truncation, tooltip, wrapping, or responsive input width. Runtime rendering was not checked.

### P2 — Tools Hub headings, search prompt and cards bypass localization

`crates/app/src/tools/tools_hub_surface_view.rs:27-32,46-58,70-181,184-197` defines user-facing monitoring copy, the hub title/description/search placeholder, category titles, tool titles and descriptions as English string literals. They therefore remain English in the Vietnamese UI.

### P2 — Schema and Data Compare result labels bypass localization

`crates/app/src/schema/schema_compare_view.rs:28-38,71-87,180-212,216-233,282-320,324-379,384-390,458-486,501-587` hardcodes the sidebar guidance/empty state, schema diff summary/categories, migration-plan labels/warnings/risk labels/DDL heading, and Data Compare description/input labels/counts/filters/row statuses/SQL preview heading. The `compare` locale contains translations for the title, snapshot/diff actions, no-diff state, and a few Data Compare controls (`crates/ui/locales/vi.yml:407-417`), but these other visible strings bypass those locale keys and remain English.

### P2 — ER Diagram empty-state guidance and count labels bypass localization

`crates/app/src/diagram_surface/diagram_canvas_view.rs:56-73` hardcodes the no-match retry hint, layout progress, large-schema search guidance and disconnected-state description. `diagram_view.rs:397-415` hardcodes “Arranging…” and supplies English singular/plural suffixes to `format_count_with_suffix` for table and relationship badges. Existing diagram locale keys cover the state titles and controls (`crates/ui/locales/vi.yml:378-400`), but not these descriptions/count labels, so the Vietnamese UI mixes in English.

ER Diagram canvas and toolbar were rechecked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`: `diagram_view.rs:44-67,389-426` provides separate empty/no-match handling, a clear-search action and wrapping toolbar controls; `diagram_canvas_view.rs:14-70,95-116` sizes the canvas to available width with a 360 pt minimum height and paints overlays within the viewport. No additional code-derived geometry issue was established for this pass; localization findings above remain. Runtime rendering was not checked.
ER Diagram Design panel was rechecked at `crates/app/src/diagram_surface/diagram_design_panel_view.rs:12-216`: top-level draft controls and FK inputs wrap; per-table column controls stay in a fixed horizontal row but total intrinsic widths remain below the supported main-pane width. Preview SQL has a bounded scroll region and Apply confirmation uses the shared dialog. Existing localization finding remains; no additional supported-width layout issue was established from code. Runtime rendering was not checked.

### P2 — ER Diagram Design panel controls bypass localization

`crates/app/src/diagram_surface/diagram_design_panel_view.rs:14-24,36-39,49-87,92-121,145-160,183-200,224-251` hardcodes the Design Draft heading/help, stale-schema warning, draft/table/column/FK actions, preview/apply controls, and confirmation dialog copy. These labels remain English in the Vietnamese locale. The fixed-width input rows were inspected; this source alone does not establish clipping at the supported window sizes.

### P2 — Agent query-result summary can crowd the Results action

`crates/app/src/agent/agent_thread_surface_view.rs:197-236` puts a dynamic row/sample/column/count summary and the “Open in Results” button in one non-wrapping horizontal row. The Agent panel can be resized down to 300 pt (`crates/app/src/app/app_types.rs:307`); at that width the text and button have no responsive wrap or alternate placement, so long count strings can push the action beyond the panel's content width. Runtime rendering was not checked.

### P1 — Query History preview can panic on UTF-8 boundary

`crates/app/src/query_workbench/query_output_actions_view.rs:284-287` truncates `preview` with `&preview[..117]` when byte length exceeds 120. A multibyte UTF-8 character crossing byte 117 can panic while rendering History. This can be triggered by SQL text containing non-ASCII comments or literals.

History layout recheck (`query_output_actions_view.rs:181-243,246-307`) confirms the 50-entry cap is accompanied by a visible “shown of matching · total” count, the filter row wraps, and entries scroll vertically. The UTF-8 slicing panic above remains the concrete finding; no separate row-overflow risk was established in this pass.

### P2 — Query History preview omits later SQL lines without an indicator

`crates/app/src/query_workbench/query_output_actions_view.rs:284-289` builds each preview from only the first two SQL lines, then adds an ellipsis only when that joined preview exceeds 120 bytes. A multi-line query with short first lines and additional clauses therefore shows no truncation marker even though later SQL is omitted. The row is clickable to open the full statement, but the displayed preview does not signal that more text exists. Code-derived information-display issue; runtime rendering was not checked.

### P1 — Explorer can panic while rendering a long Unicode data type

`crates/app/src/explorer/explorer_tree.rs:61-62` truncates `data_type` at byte 13 when its byte length exceeds 14. `explorer_table_details_view.rs:46-49` calls this while rendering column details. A database-provided type string with a multibyte character crossing byte 13 is not a valid UTF-8 slice boundary and panics during rendering.

### P1 — Query Parameters uses the Explorer-selected driver instead of the document-bound driver

`crates/app/src/query_workbench/query_view.rs:307-319,454-464` uses `active_driver()` for both the status-bar parameter count and panel discovery. Query documents can be bound to different connections (`query_session.rs:142-165`, covered by `app_tests.rs:5950-5970`), while `discover_sql_parameters_for_driver` treats `?` differently for PostgreSQL/SQL Server than SQLite/MySQL (`crates/core/src/domain/query/sql_parameters.rs:60-65`). When the selected connection and document-bound connection differ, the panel can omit real bind inputs or count a non-placeholder as one.

### P1 — Visual Query Builder uses the Explorer connection's schema catalog and dialect

`crates/app/src/visual_query_builder/visual_query_builder_view.rs:9-22` derives the builder dialect from `active_driver()` and supplies `schema.explorer.schema.table_details/views`. Query documents can be bound to a different connection (`query_session.rs:142-165`, `app_tests.rs:5950-5970`), so the picker may show another database's objects and `generate_sql` may quote identifiers for the wrong dialect (`crates/ui/src/query/visual_builder.rs:122-148`). Applying that preview to the bound document can produce invalid SQL or target an object absent from its database.

### P2 — New Connection form rows have inconsistent label-to-control gaps

`crates/app/src/connection/form_fields.rs:42-70`: Connection Name uses `Input::label`, whose renderer adds `LABEL_HELPER_GAP` (4 pt); Folder/Group paints `Label` manually and adds `SPACE_XXS` (2 pt) before the control. The controls in the same row therefore start at different vertical positions by 2 pt.

`crates/app/src/connection/form_fields.rs:245-299`: Password uses `PasswordInput::label` (4 pt gap), while SSL Mode uses `labeled_cell`, which adds `SPACE_XXS` (2 pt). Same 2 pt vertical mismatch in that row.

`crates/app/src/connection/advanced_panels.rs:225-280,367-390`: SSH Host/Port/User use integrated Input labels; SSH private key uses a manual label plus `SPACE_XXS`. Same 2 pt mismatch within the SSH row.

Relevant tokens: `crates/ui/src/theme/tokens/primitive.rs` defines `SPACE_XXS = 2.0` and `LABEL_HELPER_GAP = 4.0`.

Recheck confirms this is a real source-level mismatch in the first Connection form rows: Name's shared Input label reserves 4 pt while Group's manual label reserves 2 pt; the same difference occurs for Password/SSL Mode and SSH User/private-key rows. Host, Port, Database, and Username use the shared Input label path and do not add another gap variant.

### P2 — Query Workspace dialog actions are stacked and left-aligned

`crates/app/src/query_workbench/query_save_dialog_surface_view.rs:40-61,93-124` adds Save/Cancel and Save/Don't Save/Cancel buttons directly to the footer UI without a horizontal layout. The parent dialog card uses the default vertical layout (`crates/ui/src/components/dialog/ui.rs:305-343`), so these actions render as a vertical, left-aligned stack. Comparable confirmation dialogs explicitly put footer actions in a right-aligned row (`crates/app/src/connection/delete_dialog.rs:46-67`, `query_folder_delete_dialog.rs:41-61`). Code-derived layout finding; runtime rendering was not checked.

### P2 — Long saved-query names can paint outside their sidebar row

`crates/app/src/shell/sidebar/sidebar_query_library_view.rs:197-199` passes the full saved-query name to `sidebar_item` without truncation or a hover tooltip. The open-document list does the same with its full title and dirty marker (`sidebar_queries_view.rs:77-85`). That helper makes a full-width button (`crates/ui/src/components/nav/ui.rs:279-291`); the button allocates only the available width but lays out its label without wrapping and paints the full galley (`crates/ui/src/components/button/ui/button.rs:267-270,393-405`, `button/handlers/size.rs:58-63`). Long saved-query or document names can therefore extend past their row into adjacent sidebar content. Code-derived layout finding; runtime rendering was not checked.

### P2 — “Rename query” changes the name without asking for a replacement

The context menu labels the action “Rename query” (`crates/app/src/shell/sidebar/sidebar_query_library_view.rs:258-269`), but its handler immediately dispatches a rename command (`sidebar_activities_view.rs:196,230-243`) using either the current query-folder text as the new name or the old name plus a localized “(renamed)” suffix. No replacement-name input or confirmation is shown in this UI path. Users cannot enter the intended title through the advertised action. Code-derived interaction finding; runtime behavior was not checked.

### P2 — Query shortcut labels can overlap their painted trigger hints

`crates/app/src/shell/sidebar/sidebar_query_shortcuts_view.rs:43-51` paints each trigger at the right edge of a full-width `sidebar_item` without reserving space for it. The longest built-in label is “UPDATE by primary key” (`crates/app/src/query_workbench/query_snippets.rs:7-9`); the sidebar's minimum width leaves 200 pt of content (`app_types.rs:305`, `sidebar_surface_view.rs:104-110`). The shared button lays out its label without wrapping and paints it across the row (`crates/ui/src/components/button/ui/button.rs:267-270,393-405`). At the minimum width, the long label can collide with the `upd*` trigger drawn over the same row. Code-derived layout finding; runtime rendering was not checked.

### P2 — Long Problems entries can overflow their sidebar row

`crates/app/src/shell/sidebar/sidebar_problems_view.rs:147-155` combines line/column, the full diagnostic message, and source name into one label and passes it to `sidebar_item` without truncation or a tooltip. The full-width button uses the unwrapped label galley (`crates/ui/src/components/nav/ui.rs:279-291`, `crates/ui/src/components/button/ui/button.rs:267-270,393-405`), so long parser or database diagnostics can paint beyond the row and into adjacent sidebar content.

### P2 — Problems panel title and diagnostic sources stay in English in Vietnamese UI

`crates/app/src/shell/sidebar/sidebar_problems_view.rs:69-75,147-155,198-209` renders a literal “PROBLEMS” header and literal source labels “All sources”, “Parser”, “Lint”, “Delimiter” and “Database”. The Vietnamese locale has no corresponding translated labels (`crates/ui/locales/vi.yml:449-450` only covers the empty state and hint). The panel therefore mixes English labels into the Vietnamese UI; source inspection only.

### P2 — Files workspace surface contains untranslated English UI text

`crates/app/src/files/files_surface_view.rs:47-58,81-106` hardcodes the “WORKSPACE” heading, folder tooltip/access label, empty-state description, “Open Folder” button and “RECENT” heading. The file tree also hardcodes “FILES”, “New SQL file”, and its “New SQL here” / “Delete folder” context actions (`files_tree_view.rs:30-55,125-149`). These strings bypass the app's locale and remain English in the Vietnamese UI. Source-derived localization finding.

The Files Search tab adds more untranslated visible text: placeholders and actions such as “Find in files…”, “Replace with…”, “Find”, “Preview”, “Replace all”, “Confirm replace”, “Keep files”, “Rename from”, “Refactor”, “REPLACE PREVIEW”, and “SEARCH RESULTS” (`crates/app/src/files/files_search_view.rs:40-81,103-160`). These belong to the same Files workspace localization finding.

The Migrations tab also hardcodes its empty-state text and statuses “Pending” / “Unknown” (`crates/app/src/files/files_secondary_tabs_view.rs:18-23`, `crates/app/src/files/ide_workspace_types.rs:68-75`). The Graph tab's empty state is also literal English (`files_secondary_tabs_view.rs:47-53`); its 60-row cap does show a visible shown/total count when reached, so no cap-related finding was added.

The Tasks tab also hardcodes its command placeholder, run/cancel/confirmation labels, running status and benchmark labels (`crates/app/src/files/files_tasks_view.rs:37-70,99-113,153-164`); these remain English in the Vietnamese UI.

The Agent Context card likewise hardcodes its title, popup actions, add-context buttons and empty-state hint (`crates/app/src/files/files_agent_context_view.rs:44-56,67-114,124-179`).

The Git tab hardcodes its heading, refresh tooltip, external-change warnings/actions, status placeholder, commit placeholder/button, clean-tree message, file actions, and diff heading (`crates/app/src/files/files_git_view.rs:49-75,80-135,137-168,179-240,244-254`). These remain English in the Vietnamese UI.

The Files activity's six tab labels and their hover labels are also literal English (`crates/app/src/files/files_surface_view.rs:303-337`).

The workspace root card has additional literal status and control text (“Trusted” / “Untrusted”, “Revoke” / “Trust”, the trust hints, “Environment” and “Roots:”; `files_surface_view.rs:200-220,234-261`).

### P2 — Long directory names can overflow the Files tree row

`crates/app/src/files/files_tree_view.rs:98-111` passes a directory's full name to `sidebar_item` without truncation or a hover tooltip. The shared full-width button paints its unwrapped label beyond its allocated width when the label is longer than the available row (`crates/ui/src/components/nav/ui.rs:279-291`, `crates/ui/src/components/button/ui/button.rs:267-270,393-405`). Unlike file rows, directory rows do not attach a hover path. Long directory names can therefore spill outside the row and cannot be inspected via hover.

### P2 — Files Search silently hides matches and replacement previews past fixed caps

`crates/app/src/files/files_search_view.rs:137-146,162-174` renders at most 30 replacement previews and 40 search hits using `.take(...)`, without displaying the total count, a “more results” affordance, or pagination. If a search has more matches, the UI gives no indication that visible results are incomplete; replacement preview entries beyond 30 are likewise hidden before confirmation.

### P2 — Completed task output is silently truncated

`crates/app/src/files/files_tasks_view.rs:132-146` displays at most 800 characters of stdout and 400 of stderr with `.chars().take(...)`, without an ellipsis, truncation notice, or a scrollable view of the remainder. Longer command output is silently omitted from the completed-task UI.

### P2 — Agent Context chips hide the full item label

`crates/app/src/files/files_agent_context_view.rs:182-192` truncates every context item to 28 characters before rendering a removable chip. The chip's remove tooltip/accessibility label also receives only this shortened value (`crates/ui/src/components/agent_primitives/ui.rs:106-113`), and the chip body has no full-value hover tooltip in removable mode. Long file paths, selections, or table references cannot be inspected in full from the card before removal.

### P2 — Git status and diff views silently omit content past fixed limits

`crates/app/src/files/files_git_view.rs:173-175` renders only the first 80 changed files without a total count or “show more” action. The diff view at lines 256-263 similarly displays only the first 8,000 characters with no truncation indicator or access to the remainder. Repositories with more changed files or larger diffs therefore appear incomplete in the Git tab.

### P2 — Files activity tab strip exceeds the sidebar's minimum content width

`crates/app/src/files/files_surface_view.rs:303-348` puts all six icon tabs into one non-wrapping `ui.horizontal` row. Each `tab_frame` adds 10 pt of horizontal padding on both sides (`crates/ui/src/components/common/frames.rs:89-108`); with 12 pt icons and 4 pt gaps (`tokens/primitive.rs:15`), the row needs about 212 pt. The sidebar can be 220 pt wide but its content area is only 200 pt after 8 pt and 12 pt side padding (`app_types.rs:305`, `sidebar_surface_view.rs:104-110`). The row therefore exceeds the available width at the supported minimum, and has no scroll/wrap behavior.

### P2 — Explorer labels every non-PostgreSQL connection as SQLite

`crates/app/src/explorer/explorer_connection_row_view.rs:144-151` returns `SQLITE` for every driver other than PostgreSQL. The connection picker marks MySQL, SQL Server, and Oracle as selectable (`crates/app/src/connection/config.rs:30-36`), and `UiConnectionSummary.driver` carries the driver string (`crates/protocol/src/runtime_schema_types.rs:243-250`), so those Explorer rows display the wrong engine badge.

### P2 — Explorer marks every live connection as the active selection

`crates/app/src/explorer/explorer_surface_view.rs:204-207` distinguishes the active connection from other connections that still have live sessions. The row receives both flags (`explorer_connection_node_view.rs:50-59`), but `explorer_connection_row_view.rs:77-88` sets `is_selected` from `is_connected`; the shared tree renderer then paints the selected background and accent pill (`explorer_tree.rs:150-160`) for every live connection. When a query-bound connection remains open after switching the active connection, multiple rows look selected, obscuring which connection is active. Code-derived visual-state mismatch; runtime rendering was not checked.

### P2 — Explorer truncates long node names and foreign-key targets without exposing full values on hover

Connection, database, schema, and schema-object rows pass their labels to the shared tree row (`explorer_connection_row_view.rs:70-84`, `explorer_database_node_view.rs:38-56`, `explorer_schema_node_view.rs:55-74`, `explorer_schema_object_row_view.rs:48-80`). The selected-table Foreign Keys detail also passes the target table as `detail_text` (`explorer_table_details_view.rs:89-107`). `explorer_tree.rs:264-333` clips both labels and detail text to the available width and adds an ellipsis without a hover tooltip. Long or similarly prefixed names are therefore hard to distinguish; function labels can lose their displayed overload signature, and foreign-key targets can be unreadable. Context menus offer copy-name actions for rows, but require extra interaction. Source-only inference; runtime rendering was not checked.

### P2 — Explorer can resolve the wrong view or trigger when names repeat

`UiViewSummary` carries schema identity and `UiTriggerSummary` carries schema and table identity (`crates/protocol/src/runtime_schema_types.rs:43-47,50-58`). Yet `SchemaObjectSelection` stores views and triggers by name alone (`crates/app/src/app/app_types.rs:597-600`); opening their rows discards that identity (`explorer_schema_object_folders_view.rs:258-294,366-414`). The detail resolver then picks the first object with that name (`schema_object_resolver.rs:21-38`). When view names repeat across schemas or trigger names repeat across tables, selecting a later row can show another object's definition and metadata; the selected-row predicate also highlights every matching name (`explorer_schema_object_folders_view.rs:259-262,367-370`). Code-derived selected-object identity defect; runtime rendering was not checked.

### P2 — Explorer child-folder expansion state is shared by schema name across connections

`crates/app/src/explorer/explorer_schema_node_view.rs:34` scopes a schema node's persistent ID by `connection_id`, but `explorer_table_folder_view.rs:30` and `explorer_schema_object_folders_view.rs:105,149,192` scope child-folder IDs only by folder kind and schema. Switching between connections with the same schema name therefore reuses the Tables/Views/Functions/Triggers open state; the tree nodes are connection-specific while their child folders are not.

### P2 — Long workspace-session names push Settings actions out of the row

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, `crates/app/src/settings/settings_general_view.rs:110-131` puts the session-name button, Restore, Duplicate, and Delete in one non-wrapping horizontal row. Session names are user-defined and saved without a length limit (`workspace_session.rs:286-296`); the Settings content is narrowed by its 196-244 pt navigation rail and centered reading measure (`settings_surface_view.rs:45-82,95-104`). A sufficiently long name can therefore push trailing actions beyond the visible row. **P2 — Long saved-session names can hide Settings actions.** Code-derived; runtime rendering was not checked.

Settings General was rechecked at `crates/app/src/settings/settings_navigation_view.rs:20-91` and `settings_general_view.rs:25-131`: navigation groups render as full-width buttons and the content scrolls vertically; language and preference controls stack/wrap, while saved workspace-session actions share a non-wrapping row, matching the P2 above. Runtime rendering was not checked.

## Predicted UI risks (not runtime-confirmed)

### P2 — SQLite Browse button uses a fixed vertical offset

`crates/app/src/connection/view.rs:478-502` positions Browse with `ui.add_space(20.0)`. The adjacent input positions its control after a label row whose height comes from `LABEL_FONT_SIZE` plus `LABEL_HELPER_GAP` (`crates/ui/src/components/form/ui.rs:39-47`, `crates/ui/src/components/input/text.rs:135-140`). The Browse offset is therefore independent of the label metrics and can diverge when font scaling changes; exact visible displacement remains runtime-unconfirmed.

### P2 — Query Messages hides entries older than the latest 20

`crates/app/src/query_workbench/query_output_panes_view.rs:24-35` renders `messages.iter().rev().take(20)` in a scroll area, while the Messages tab badge displays the full message count (`query_output_tabs_view.rs:156-160`). There is no older-messages indicator or control to reveal the rest, so once a document has more than 20 notices/errors, older entries cannot be read from the Messages pane even though the badge counts them. Code-derived information-access issue; runtime rendering was not checked.

### P2 — Query result tabs can overflow the results pane

`crates/app/src/query_workbench/query_results_surface_view.rs:156-163` draws every result tab in a single `ui.horizontal` loop, with no wrapping or horizontal scroll container. A script returning enough result sets can extend the strip beyond the pane width and leave later result tabs inaccessible; runtime layout was not checked.

Recheck at `query_results_surface_view.rs:151-194` confirms the result selector is one unscrollable, non-wrapping row. Each tab supports select and context actions (pin/unpin, close), but those actions do not provide another route to an offscreen tab; the overflow risk remains.

### P2 — Query Results status row can crowd Export in a narrow dock

`crates/app/src/query_workbench/query_results_surface_view.rs:44-85` puts the pin button, dynamic row-count/duration label, Export button, and open-in-tab button in one `ui.horizontal` row. The right output dock can be as narrow as 240 pt (`query_layout_surface_view.rs:82-85`), and the status label grows for sampled results (`query_results_surface_view.rs:67-74`); this row has no wrapping or width reduction, so its trailing actions can run beyond the pane. Code-derived layout risk; runtime rendering was not checked.

The output-pane tab chrome switches to icon-only tabs below 520 pt, and the Results grid toolbar (`crates/app/src/result_grid/result_grid_toolbar_view.rs:32-56`) wraps its controls. A recheck found that the icon-only right-dock tab strip still exceeds the minimum dock width; see the finding below. No separate toolbar overflow defect was established.

### P2 — Query output tab chrome still overflows at the minimum right-dock width

`crates/app/src/query_workbench/query_layout_surface_view.rs:73-93` permits the right dock to be 240 pt wide. At that width, `query_output_tabs_view.rs:24-99,109-157` puts five icon tabs and four chrome buttons on one non-wrapping row. Even after labels disappear below 520 pt, each tab frame adds 20 pt horizontal padding around its 12 pt icon (`crates/ui/src/components/common/frames.rs:89-108`, `crates/ui/src/theme/tokens/primitive.rs:121`), requiring at least 160 pt for tabs; four IconSm controls each allocate 26 pt (`crates/ui/src/theme/tokens/component/button.rs:56-60`), requiring another 104 pt. The 264 pt minimum already exceeds the 240 pt dock before inter-item spacing, result/message badges, and any active Explain request label. No further compact mode, wrapping, or horizontal scrolling exists for this row, so trailing tabs or controls can be clipped/overlap in the narrow right dock. Code-derived geometry finding; runtime rendering was not checked.

### P2 — Result-grid header clips long names, data types, and sort indicators

`crates/app/src/result_grid/result_grid_header_content_view.rs:23-40,75-106` clips the header name, type, and sort glyph to the column rect, but lays out the name and type without ellipsis or a hover tooltip. Long labels are cut off; when sorted, the arrow is positioned after both full text widths and can also land outside the clip. Unresized columns start at 180 pt and auto-fill within 180–520 pt (`crates/app/src/table/table_data_state.rs:247-263`); runtime rendering was not checked.

Result cell values were checked at `crates/app/src/result_grid/result_grid_cell_surface_view.rs:84-151`: values are ellipsized to the cell width, with the full value available on hover when it exceeds 36 bytes or the measured width. No additional code-only value-clipping defect was established; rendering was not checked at runtime.

### P2 — Date cell editor controls exceed the narrowest resizable column

`crates/app/src/result_grid/result_grid_cell_editor_surface_view.rs:51-59,164-178` shrinks the child UI by 2 pt on each side, then reserves 24 pt for the calendar control and enforces a 40 pt minimum input width. The actual IconSm button allocates 26 pt (`crates/ui/src/theme/tokens/component/button.rs:56-60`), making the controls at least 66 pt wide. At the minimum 60 pt column width (`crates/app/src/table/table_data_state.rs:116,164-168`), the editor's inner area is 56 pt and the controls extend 8 pt past the cell's right edge; columns below 68 pt clip some portion of the input or calendar button. Code-derived geometry defect; runtime rendering was not checked.

The date picker popup itself was checked at `result_grid_cell_editor_surface_view.rs:190-208` and `crates/ui/src/components/calendar/ui.rs:127-136,564-574`: its size is clamped to available screen width and its position is clamped to the content rectangle; the calendar grid reduces cell size to fit. No separate code-only popup placement defect was established.

### P2 — Messages pane silently hides all but the latest 20 entries

`crates/app/src/query_workbench/query_output_panes_view.rs:24-34` renders `messages.iter().rev().take(20)` inside a scroll area, while `active_messages()` returns the full stored slice (`query_state.rs:131-135`) and the Messages tab badge counts the full slice (`query_output_tabs_view.rs:156-160`). Older entries cannot be reached in the pane, and the badge gives no indication that the list is capped.

Recheck confirms individual messages use labels inside the available-width ScrollArea, so long text can wrap and scroll vertically; the inaccessible older-than-20 entries and full-count badge remain the concrete issue. No additional message-row layout defect was established.

### P2 — SQL editor viewport exceeds the right-dock editor pane minimum

`query_layout_surface_view.rs:82-85` allows the right-dock editor pane to be 120–160 pt wide, but `query_editor_surface_view.rs:59-65` always passes at least 280 pt to `SqlEditor::show`, which allocates its viewport at that requested size (`crates/ui/src/editor/renderer.rs:393-405`). In the supported narrow/right-dock layout, the editor viewport can exceed its allocated pane and be clipped at the pane boundary. Code-derived layout risk; runtime rendering was not checked.

The editor canvas rendering was also checked at `crates/ui/src/editor/renderer.rs:332-355,393-430,798-812`: line-number gutter width grows with line count, horizontal content is clipped to the viewport after the gutter, and font size is supplied by the editor preference. No separate code-only defect was established in those mechanics; the fixed 280 pt minimum viewport is tracked above.

### P2 — Query editor popups can cover the right output dock when the editor is narrow

Find is fixed at 320 pt and positioned relative to `editor_rect` without being constrained to it (`query_search_view.rs:17-29`). Completion (460 pt), signature help (440 pt), and rich hover docs (380–520 pt) clamp against the full screen content rect rather than the editor pane (`query_completion_popup_view.rs:64-72`, `query_editor_support.rs:76-104,362-389`). The right-dock layout can allocate an editor as narrow as 120–160 pt (`query_layout_surface_view.rs:82-85`), so these editor popups can extend over the adjacent Results dock. Runtime placement was not checked.

### P2 — Transaction controls can overflow a narrow query surface

`crates/ui/src/components/transaction/ui.rs:72-159` places status, optional pending-change badge, isolation level, and transaction buttons in one `ui.horizontal` row with no wrap or compact variant. At constrained workspace widths, especially with pending changes and an active transaction, the fixed content can exceed the available width; runtime layout was not checked.

### P2 — Query status metadata can overflow its fixed-height row

`crates/app/src/query_workbench/query_status_bar_surface_view.rs:30-113` allocates one 24 pt row and renders cursor, optional selected-line range, driver, schema, transaction, parameter, and diagnostic labels without wrapping or a compact/overflow mode. A long selection plus active transaction and diagnostic/parameter counts can exceed a narrow workspace width; runtime layout was not checked.

### P2 — Visual Query Builder rows can overflow at narrow workspace widths

`crates/app/src/visual_query_builder/visual_query_builder_surface_view.rs:160-197,265-335` places several fixed-width inputs and action buttons in single `ui.horizontal` rows without wrapping. The join and order/limit rows can request over 500 pt, so they can overflow the main editor area at the app's narrow supported widths; runtime layout was not checked.

### P2 — Insert Row column headers can push actions out of the dialog card

`crates/app/src/table/table_insert_row_surface_view.rs:155-190` renders each column name, data type, requirement label, optional default value, and writable-field actions in one non-wrapping `ui.horizontal` row. The dialog is fixed at 620 pt (`:39-42`); long names, types, or default expressions can consume the available header width before the action buttons are laid out, making those controls crowd or clip. Code-derived layout risk; runtime rendering was not checked.

### P2 — Table conflict diff has no horizontal access for wide values

`crates/app/src/table/table_conflict_dialog_surface.rs:56-85` displays a five-column diff grid inside a 740 pt dialog. Its `ScrollArea` sets only a maximum height; horizontal scrolling defaults off. `draw_diff_row` renders complete column names and cell values (`:128-158`), and `cell_text` preserves the full string, so long text/JSON values can expand the grid past the dialog and leave right-side columns inaccessible. Code-derived layout risk; runtime rendering was not checked.

### P2 — Table Data toolbar has fixed-width content in non-wrapping rows

`crates/app/src/table/table_data_toolbar_surface_view.rs:59-90` puts mutation controls, Export, and the SQL WHERE editor in a single `ui.horizontal` row. The WHERE editor reserves a minimum width of 240 pt (`:205-208`), while mutation controls can add a read-only notice, missing-primary-key message, pending-change summary, and selected-row badge (`table_data_mutation_toolbar_view.rs:31-91`). The footer likewise combines Save/Discard/Refresh with pagination and a page-size selector in one horizontal row (`table_data_toolbar_surface_view.rs:100-118`). At constrained workspace widths these fixed controls can run past the available width; filter chips use `horizontal_wrapped`, but the main toolbar and footer do not. This is a code-based layout risk, not runtime-confirmed.

### P2 — Table Data conflict banner actions overflow narrow content panes

`crates/app/src/table/table_data_mutation_toolbar_view.rs:211-220,239-284` puts the failure text and all actions in one non-wrapping `ui.horizontal` row. For a row-level conflict (`failure.target.is_some()` and code `CONFLICT`), it renders Reload row, Discard local change, Resolve conflict, and Retry together; the message gets a minimum 80 pt, while the code reserves 520 pt for actions without a wrap or scroll fallback. At the native window's supported minimum width, the Table Data content pane can be narrower than that combined row, leaving trailing recovery actions outside the visible area. Code-derived narrow-layout defect; runtime rendering was not checked.

### P2 — Table Data page-size selector bypasses the staged-change paging guard

`crates/app/src/table/table_data_pagination_view.rs:33-109` disables first/previous/next/last while `has_staged_changes`, but the page-size Select at `:114-138` stays enabled. Changing it emits `ResetPage`; `table_data_view.rs:296` routes that to `reset_table_data_page`, which changes the offset and reloads without checking staged changes (`table_editor_view.rs:275-278,194-233`). The page can therefore switch away from rows with queued edits even though the navigation controls are visibly blocked, leaving those pending edits out of view. Code-derived UI/state inconsistency; runtime behavior was not checked.

### P2 — Table Data placeholder messages stay in English in the Vietnamese UI

`crates/app/src/table/table_data_placeholder_view.rs:41-50,65-75` builds the loading, failure, empty-table headings and helper text as English literals; only the Retry button uses a locale key (`:55-59`). These states therefore remain partly English when the app uses Vietnamese. Code-derived localization finding; runtime locale rendering was not checked.

### P2 — Table Data filter chips show English operator names

`crates/app/src/table/table_data_filter_view.rs:27-35,59-72` maps text operators to the visible literals `contains`, `starts`, and `ends`; these chip labels are not localized in the Vietnamese UI. Symbolic operators remain language-neutral. Code-derived localization finding; runtime locale rendering was not checked.

### P2 — Table record inspector rows can push Inspect off the narrow side panel

`crates/app/src/result_grid/result_grid_view.rs:100-134` caps the record inspector at 320 pt (or 45% of available width). `result_grid_record_surface_view.rs:113-145` then places the dynamic field name, a monospace preview of up to 80 characters, and the Inspect button in one non-wrapping `ui.horizontal` row. The preview does add an ellipsis after 80 characters, but exposes no full-value tooltip; a long field name and preview can still crowd the button in the narrow panel. Code-derived layout risk; runtime rendering was not checked.

Recheck confirms the inspector scrolls vertically but each field row remains a single non-wrapping horizontal row (`result_grid_record_surface_view.rs:90-135`). The separate full-record table truncates values and exposes copy-on-hover (`result_grid_record_surface_view.rs:24-66`); that behavior does not resolve the Inspect-button crowding in the record list above.

### P2 — Cell Inspector JSON Tree silently stops after 400 lines

`crates/app/src/result_grid/result_grid_inspector_surface_view.rs:182-187` renders `json_tree_lines(value, 400)` inside a scroll area. `crates/app/src/table/cell_inspector.rs:68-77,80-83` stops traversal when that limit is reached, but does not append an omitted-lines indicator; a large JSON value therefore appears to end normally while part of its tree is missing.

Recheck of the neighboring value states (`result_grid_inspector_surface_view.rs:44-50,108-121,187-198`) confirms display-truncated cells show a warning and byte export is disabled when bytes are truncated. The JSON-tree line cap remains a distinct silent cutoff; no new control-layout defect was established in this pass.

### P2 — Cell Inspector repeats the truncation warning in Hex/Base64 mode

`crates/app/src/result_grid/result_grid_inspector_surface_view.rs:44-50` always displays the truncated-value warning before rendering the selected mode. When the value kind is Bytes and mode is Hex or Base64, `draw_bytes` displays the same warning again and returns (`:190-197`). A truncated byte value therefore shows duplicate warning text in the dialog. Code-derived UI defect; runtime rendering was not checked.

### P2 — Explorer connection-load error card can crowd its actions at minimum sidebar width

`crates/app/src/explorer/explorer_surface_view.rs:119-151` places the alert icon, “Could not load connections” label, Retry button, and New connection button in one horizontal row. The sidebar can be as narrow as 220 pt (`crates/app/src/app/app_types.rs:305-306`), before card padding and row spacing consume width. The nested right-aligned action group can therefore crowd or clip the alert text/actions in this supported layout. This is a code-based narrow-width risk; runtime rendering was not checked.

### P2 — Explorer schema-loading status crowds its helper text in a narrow sidebar

`crates/app/src/explorer/explorer_schema_feedback_view.rs:72-90` places the spinner, localized loading label, and “Large databases may take a moment.” helper in one `ui.horizontal` row. At the sidebar's 200 pt minimum content width (`app_types.rs:305-306`, `sidebar_surface_view.rs:103-110`), the card's inner padding leaves less room for the three elements, with no compact state or explicit wrapping layout. The status and helper can crowd or clip while schema introspection is running. Code-derived narrow-width risk; runtime rendering was not checked.

Explorer first-entry states were rechecked at `explorer_surface_view.rs:83-156,180-205` and schema loading feedback at `explorer_schema_feedback_view.rs:20-92`: loading, failed, empty, and ready catalogs render distinct states; the empty state routes to New Connection, while failure provides Retry and New connection. The connection-load error and schema-loading rows both have narrow-sidebar crowding risks; English status text is already in the localization inventory.

### P2 — Table Structure truncates long column names without exposing the full name

`crates/app/src/table/table_structure_surface_view.rs:274-298` displays `column.name` through `truncate_ellipsis(..., 32)`. The hover text on that label contains only identity/generated/unique/collation metadata and never includes the original column name. Column identifiers longer than 32 characters therefore cannot be read from this surface, unlike data types and defaults which expose their full values on hover.

Structure-tab recheck confirms the horizontal scroller exposes the trailing Default Expression and Actions columns, the filter searches name/type/default, and zero matches show a distinct empty state. The long-name hover still omits the name itself, matching the existing finding; no separate table-layout issue was established.

### P2 — Table Relations clips source/target column lists without a full-value tooltip

`crates/app/src/table/table_relations_surface_view.rs:115-138` joins source and target column names into monospace labels but attaches no hover text. The table uses fixed 34 pt rows (`:75-96`), and the shared table renderer clips each cell to its row rect (`crates/ui/src/components/table/ui.rs:473-489`). Composite foreign keys or long identifiers can therefore be clipped with no way to inspect the complete column list from this page.

### P2 — Table Relations filter ignores referenced columns

`crates/app/src/table/table_relations_surface_view.rs:31-49,170-178` matches the constraint name, target table, and source columns, but omits `to_columns` (which the same table displays in its Target Columns column) and `to_schema`. Searching for a referenced column or schema therefore reports no matching foreign key even though it appears in the unfiltered list. Code-derived filter/UI mismatch; runtime behavior was not checked.

Relations-tab recheck confirms the table scrolls horizontally and long constraint/target-table names expose their full text on hover, but source/target column-list labels remain clipped without full-value tooltips. The filter's omitted target columns/schema are a separate issue from that display clipping.

### P2 — Table Indexes filter omits several visible index fields

`crates/app/src/table/table_indexes_surface_view.rs:47-58` filters by index name and key columns only. It does not search the visible INCLUDE columns, method, predicate, status, or full definition, so a user filtering by one of those displayed values gets a no-match empty state. Code-derived filter/UI mismatch; runtime behavior was not checked.

Indexes-tab recheck confirms the table scrolls horizontally and name/key/include/method/predicate/status cells expose contextual hover text (the predicate tooltip includes the full definition). The incomplete filter haystack remains a separate issue from the readable hover details.

### P2 — Table Metadata clips long constraint and dependency values without full-value tooltips

`crates/app/src/table/table_metadata_surface_view.rs:294-322,410-441` paints constraint names/expressions/details and qualified dependency names/details as plain labels without hover text. Both tables use fixed 34 pt rows (`:53-65,114-128`), while the shared table renderer clips each cell to the row rect (`crates/ui/src/components/table/ui.rs:473-489`). Long identifiers, composite expressions, or relationship details can be cut off with no way to inspect the full value from this surface.

Table Metadata recheck confirms both tables provide horizontal scrolling and explicit empty states. The constraints category filter and dependency direction/search controls report counts, but the fixed-height cells still clip long names/expressions/details without exposing the full text; the existing finding remains applicable.

### P2 — Table Metadata dependency search ignores the visible Kind column

`crates/app/src/table/table_metadata_surface_view.rs:355-359` filters dependencies by name, schema, and details only. The same table displays the dependency kind as TABLE, VIEW, FK, TRIGGER, FUNCTION, or SEQUENCE (`:399-408`), but the kind is neither part of the search haystack nor exposed as a separate filter. Searching for a visible kind can therefore return an empty state while matching dependencies remain in the table. Direction is separately filterable, so this finding is limited to Kind. Code-derived filter/UI mismatch; runtime behavior was not checked.

### P2 — Table Metadata constraint search ignores the visible Type badge

`crates/app/src/table/table_metadata_surface_view.rs:301-304,339-344` renders `ConstraintRow.kind` in the Type column but `ConstraintRow::matches` searches only name, expression, and details. Searching for a displayed type such as `CHECK` or `PRIMARY KEY` can therefore show no results even when rows of that type are present. Code-derived filter/UI mismatch; runtime behavior was not checked.

### P2 — Schema Workbench object fields overflow the card at narrow workspace widths

`crates/app/src/schema/schema_workbench_form.rs:37-55` places the Schema and Table/Object Name fields in one non-wrapping `ui.horizontal` row with fixed widths of 220 pt and 280 pt plus spacing. `schema_workbench_surface_view.rs:118-126` caps the enclosing form to the available main-pane width but does not adapt the field row. When the main pane is narrower than roughly 516 pt, the second field extends past the card content. The app supports an 800 pt window and keeps an activity rail and sidebar, so this layout can occur at the supported minimum; runtime rendering was not checked.

Column-mode recheck confirms this same fixed Schema + Table/Object Name row appears before the mode-specific controls when Alter opens the workbench. The next Column row's Table/Type inputs total about 340 pt plus labels and spacing; no separate overflow was established for that row. The shared top-row width defect remains the actionable finding for this flow.

Schema Workbench Views mode was checked at `crates/app/src/schema/schema_workbench_form.rs:37-55,411-459` and `schema_workbench_surface_view.rs:45-76,118-143`: the query presets are in a wrapping row and the SELECT editor fills the card width inside the main vertical scroll area. No additional Views-specific layout defect was established; the shared fixed-width Schema + Object Name row finding above also applies. Runtime rendering was not checked.

### P2 — Schema Workbench Table Designer column rows exceed the main pane width

`crates/app/src/schema/schema_workbench_form.rs:762-846` places the column name input (150 pt), type selector (120 pt), PK/Nullable/AutoInc controls, default input (130 pt), and up to three icon actions in a single `ui.horizontal` row. The surrounding panel has no horizontal scroll or responsive row layout. This row needs substantially more than 500 pt, while the main pane at the app's supported 800 pt window width is narrower after the activity rail and sidebar; controls at the right edge can be clipped or pushed out of view. Runtime rendering was not checked.

### P2 — Table Designer headings can drift from their column controls

`crates/app/src/schema/schema_workbench_form.rs:727-742` positions the Table Designer headings with manual spacers (4/75/55/10 pt), while the corresponding editor row at `:762-805` uses fixed 150/120/130 pt controls plus checkbox and button widgets. Because the two rows do not share column widths/layout, heading alignment depends on text metrics and egui item spacing; headings such as Data Type and PK can drift from their controls. Code-derived alignment risk; runtime rendering was not checked.

### P2 — Schema Workbench Index Designer fields overflow narrow cards

`crates/app/src/schema/schema_workbench_form.rs:466-514` places Target Table (200 pt), Index Method (140 pt), and Columns CSV (260 pt) in one non-wrapping horizontal row; the optional predicate input below is fixed at 500 pt. The definition card only receives the main pane width (`schema_workbench_surface_view.rs:118-126`), so these controls can extend beyond the card at the supported minimum window width. There is no horizontal scroll or width adaptation for this mode; runtime rendering was not checked.

### P2 — Schema Workbench Foreign Key constraint fields overflow narrow cards

`crates/app/src/schema/schema_workbench_form.rs:583-607` places Reference Schema (160 pt), Reference Table (200 pt), and Reference Columns CSV (200 pt) in one non-wrapping `ui.horizontal` row, with extra gaps between cells. The row exceeds the narrow definition card width available at the supported minimum window size; the fields have no responsive width or horizontal scroll. Runtime rendering was not checked.

### P2 — Schema Workbench Trigger Designer fields overflow narrow cards

`crates/app/src/schema/schema_workbench_form.rs:246-326` places Target Table (200 pt), Timing (140 pt), and Events CSV (220 pt) in one non-wrapping horizontal row, plus spacing between fields. The row is wider than the definition card at the supported minimum window width, and no scroll or responsive sizing is provided. The Trigger Designer title and two preset buttons also share a non-wrapping `horizontal` row. The body textarea below adapts to available width; these rows do not. Runtime rendering was not checked.

Trigger Designer recheck at `crates/app/src/schema/schema_workbench_form.rs:246-321` confirms both fixed rows remain non-wrapping, while Trigger Body uses an available-width textarea. The existing P2 finding covers these overflows; no separate defect was established.

### P2 — Schema Workbench dependency grid has no horizontal access for long object names

`crates/app/src/schema/schema_workbench_secondary_view.rs:38-67` renders From/Relation/To values in a plain three-column `egui::Grid`. The workbench main surface wraps the page in a vertical-only ScrollArea (`schema_workbench_surface_view.rs:45-48`); the grid has no cell truncation, tooltip, max column width, or horizontal scroll. Long schema/object names can make the grid wider than the viewport and leave the trailing relationship target inaccessible. This is a code-based layout risk; runtime rendering was not checked.

### P2 — Dependency filter matches object kinds hidden from the results

`crates/app/src/schema/schema_workbench_secondary_view.rs:51-61` includes `from_kind` and `to_kind` in the filter haystack, but the result columns at `:64-70` display only schema/name and relation. Searching for a kind such as `Table` can therefore return rows without showing which displayed object matched that query, making filter results ambiguous. This is a code-derived UX finding; runtime rendering was not checked.

### P2 — New Connection SSL mode labels bypass localization

`crates/app/src/connection/config.rs:89` defines the four user-facing SSL mode labels as English string literals, and `form_fields.rs:285-290` passes them directly to `SegmentedTabs` instead of locale keys. The SSL selector therefore remains English when the app is set to Vietnamese. This is established by the source; runtime locale rendering was not checked.

### P2 — SSH tunnel qualification hint bypasses localization

`crates/app/src/connection/view.rs:20-22` defines the user-facing SSH caveat as a direct English constant, rendered by `advanced_panels.rs:213-216` without a locale key. It therefore remains English in the Vietnamese locale. This is source-level evidence; runtime locale rendering was not checked.

### P2 — Cloud preset and authentication choices bypass localization

`crates/app/src/connection/advanced_panels.rs:54-56` hardcodes “None (manual)” and `crates/app/src/connection/config.rs:90` defines the auth tabs as “Password” and “Ephemeral token”. These user-facing choices are passed directly to Select/SegmentedTabs rather than locale keys, so the Cloud Presets panel stays partly English in the Vietnamese locale. This is source-level evidence; runtime locale rendering was not checked.

### P2 — New Connection environment options bypass localization

`crates/app/src/connection/config.rs:88` hardcodes “Development”, “Staging”, “Production”, and “Custom”; `form_fields.rs:101-106` passes those labels directly to `SegmentedTabs`. The environment selector therefore stays English in the Vietnamese locale. This is source-level evidence; runtime locale rendering was not checked. The adjacent safety-policy labels use locale keys. The SQLite + Production combination is separately logged below after a focused row-width review.

## Localization findings

The following surfaces contain user-facing English literals instead of locale keys. These are direct source findings; runtime locale screenshots were not checked.

- Query output Chart and Messages: `crates/app/src/query_workbench/query_output_panes_view.rs` — “No result to chart”, “No data to chart”, “No numeric columns”, “Type”, “Agg”, “Series”, “No messages yet”, and its helper text.
- Query output History/Explain: `crates/app/src/query_workbench/query_output_actions_view.rs` — examples include “Replay”, “Open in a new editor”, “No query plan yet”, “Raw JSON”, “Copy plan”.
- Query Editor controls: `crates/app/src/query_workbench/query_actions_surface_view.rs:49-65,135-190`, `query_shell_surface_view.rs:14-18`, `query_run_control_view.rs:35-60`, `query_view.rs:116-123`, `query_parameters_view.rs:18-51`, `query_snippets_surface_view.rs:14-28`, `query_transaction_surface_view.rs:30-46`, `query_status_bar_surface_view.rs:30-113`, `visual_query_builder_surface_view.rs:14-345`, and `crates/ui/src/components/transaction/ui.rs:134-159` — menu headings, editor/prediction settings, visual-builder labels, run tooltips, parameter labels/helper text, snippet labels, transaction/status labels, and “No connection” are direct English literals. `query_completion_popup_view.rs:228-239` also hardcodes completion kind labels (“key”, “table”, “view”, “column”, “fn”, “schema”, “join”, “cte”).
- Query results controls: `crates/app/src/query_workbench/query_results_surface_view.rs:42-73,185-220` and `query_output_tabs_view.rs:23-80` — stale-result banners, pin/open/close actions and output-dock tooltips are direct English literals.
- Settings: `crates/app/src/settings/settings_appearance_view.rs`, `settings_editor_view.rs`, `settings_backup_view.rs`, `settings_keybindings_view.rs`, `settings_diagnostics_view.rs`, `settings_system_view.rs` — user-facing labels, descriptions, statuses, and actions in English literals; Data Grid specifically hardcodes “DATA GRID”, “Page size”, “Show row numbers”, and “Wrap cell text”, while Connections hardcodes its section title, both checkbox labels, and password-storage note; AI Providers hardcodes the section title, both checkbox labels, “Active provider:” and its API-key note. Security hardcodes its title and both warning checkbox labels. Advanced hardcodes its title, both option labels, and settings-schema version text. Appearance hardcodes “APPEARANCE”, “Light”, “Dark”, “Reduce motion”, and both help descriptions; Editor hardcodes “EDITOR”, “Font size”, “Tab width”, “Schema completion”, “AI PREDICTION”, “SQL LINT”, and its option/help text. Keybindings hardcodes its title, search placeholder, reset action, and conflict warning. Backup hardcodes section/form labels, provider guidance, actions, and destructive confirmation text. Diagnostics hardcodes the summary headings, recent-error empty state, copy/export actions, and redaction note. These panes remain English when the app locale is Vietnamese.
- Schema Workbench: `crates/app/src/schema/schema_workbench_surface_view.rs`, `schema_workbench_form.rs`, and `schema_workbench_secondary_view.rs` — sidebar modes, form labels/actions, DDL preview, dependency/docs/history headings and status text are direct English literals, so these surfaces remain English in the Vietnamese locale.
- Agent panel: `crates/app/src/agent/agent_header_view.rs`, `agent_thread_surface_view.rs`, `agent_surface_view.rs`, and `crates/ui/src/components/agent_composer/ui.rs` — mode labels, header tooltips, status labels, confirmation actions, empty-state suggestions, context badges, composer title/placeholders, and Send/Stop labels are direct English literals.
- Table Data mutation dialogs: `crates/app/src/table/table_mutation_dialog_surface.rs:36-66,90-203` — unapplied-change confirmation and Pending Changes titles, descriptions, action labels, and row summaries are direct English literals, so those dialogs remain English in the Vietnamese locale. Staged-value rows themselves use wrapped layout.
- Result-grid column header menu: `crates/app/src/result_grid/result_grid_header_menu_view.rs:28-199` — sort, copy, reorder, hide/show, and layout-reset actions are direct English literals and remain English in the Vietnamese locale.
- Table views: `crates/app/src/table/table_structure_surface_view.rs`, `table_indexes_surface_view.rs`, `table_relations_surface_view.rs`, `table_metadata_surface_view.rs`, `table_profile_surface_view.rs`, `table_ddl_surface_view.rs` — titles, filters, columns, actions, and explanatory text in English literals. Indexes labels truncated cell values with hover text; the structure page has the separate long-column-name tooltip finding above.
- Explorer connection states and context menu: `crates/app/src/explorer/explorer_connection_node_view.rs:76-90`, `explorer_connection_row_view.rs:155-230`, and `explorer_surface_view.rs:115-145` — connection hints, menu actions, load/error text and buttons are direct English literals.
- Explorer filter popup: `crates/app/src/explorer/explorer_toolbar_view.rs:99-140` — “Name match”, “Object kinds”, object-kind options, and “Reset” are direct English literals, so the popup remains English in the Vietnamese locale.
- Explorer table context menu: `crates/app/src/explorer/explorer_table_row_view.rs:140-231` — table actions (“View Data”, “View Structure”, SQL generators, copy actions, and refresh) are direct English literals and remain English in the Vietnamese locale.
- Explorer table details: `crates/app/src/explorer/explorer_table_details_view.rs:26-102` — “Columns”, “Foreign keys”, “No foreign keys”, and “Indexes” are direct English literals.

### P2 — Schema Workbench History metadata row can overflow horizontally

`crates/app/src/schema/schema_workbench_secondary_view.rs:166-193` places the full timestamp, object-kind badge, full object name, success badge, and safety badge in one non-wrapping `ui.horizontal` row. Names and safety labels come from recorded execution metadata; at the minimum window width or with long identifiers, the row's combined intrinsic width can exceed the card width, pushing status badges beyond the visible area. The SQL body is in a separate `CodeBlock`, so this finding is limited to the metadata row.

History mode recheck at `crates/app/src/schema/schema_workbench_secondary_view.rs:123-231` confirms a distinct empty state, SQL in a CodeBlock, and Open/Copy actions below each entry. The metadata row still combines timestamp, object name, and two badges without wrapping, matching the existing P2; no separate action-row defect was established from source.

### P2 — Schema Workbench Docs enables Open as query with empty content

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, `crates/app/src/schema/schema_workbench_secondary_view.rs:101-113` renders the Open as query button without an enabled-state condition, then suppresses its action when `docs_markdown` is empty. The state initializes `docs_markdown` to an empty string (`crates/app/src/schema/schema_workbench.rs:209`), so the button initially appears active but does nothing when clicked. **P2 — An enabled-looking Docs action gives no feedback when its content is empty.** Code-derived; runtime interaction was not checked.

### P2 — Schema Workbench sidebar modes can be clipped with no vertical scrolling

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, `schema_workbench_surface_view.rs:23-38,155-171` renders 15 mode buttons in a single vertical flow. The shared sidebar surface clips its content to a fixed content rectangle and does not wrap it in a ScrollArea (`sidebar_surface_view.rs:74-104,114-124`); each small button is at least 28 pt high (`crates/ui/src/components/button/handlers/size.rs:20-25`). The mode list alone is at least 420 pt, before 14 inter-item gaps and the heading/description; the native app allows a 560 pt minimum window height (`crates/native-app/src/main.rs:453-455`), while the sidebar reserves height for its chrome. Thus the lower Schema Workbench modes can fall below the clipped area and cannot be reached by scrolling. **P2 — Some workbench modes may be inaccessible in a short window.** Code-derived; runtime rendering was not checked.

### P2 — Schema Workbench dependency filter shows a blank table for no matches

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, `crates/app/src/schema/schema_workbench_secondary_view.rs:26-61` displays an empty-state label only when the loaded edge list itself is empty. When edges exist but none match `dependency_filter`, the loop skips every edge after drawing the From/Relation/To headers, leaving a blank result table with no no-match message. **P2 — Filtered dependency results give no empty-state feedback.** This is code-derived; runtime rendering was not checked.

### P2 — Schema Workbench DDL Preview toolbar overflows narrow content panes

`crates/app/src/schema/schema_workbench_form.rs:868-901` puts the “Live Planned DDL Preview” title and both full-text actions (“Apply DDL to Database”, “Open in SQL Editor”) into one `ui.horizontal` row without wrapping or a compact-label fallback. At narrow workspace widths the combined minimum width exceeds the available form width, so the last action can be clipped or extend past the pane. The form itself caps at 720 pt but does not impose a matching minimum width.

### P2 — Docs Export shows Open as query as enabled with no content

`crates/app/src/schema/schema_workbench_secondary_view.rs:102-112` renders Open as query without calling `.enabled(...)`, so the shared button remains enabled by default (`crates/ui/src/components/button/ui/button.rs:69-81`). Its action is added only when the markdown is nonempty; the field starts empty (`crates/app/src/schema/schema_workbench.rs:209`), and users can also clear it. Clicking the apparently active button then does nothing. Code-derived interaction/UI state mismatch; runtime was not checked.

## Reviewed areas with no code-only finding

Welcome shell geometry and quick-action cards (responsive 4/2/1-column thresholds, text wrapping, hover and keyboard semantics; no additional code-only finding), activity bar (button states and selection treatment checked; English tooltip/accessibility labels finding appears above), topbar (connection label, actions and Quick Open checked; driver-badge and localization findings appear above), status bar (identity/runtime status/right controls; long-schema width finding appears above), sidebar shell, workspace tabs, query layout/editor/context strip, Save Query As single field (shared Input component; no field alignment or width defect established), Connection dialog diagnostics/footer (five rendered slots match the five diagnostic stages; messages truncate), engine picker and SQLite file selector (full-width select; file row has allocated input and Browse widths), Tags & Metadata panel (single labeled input fills the card), Explorer connection status hints (full hint text is available on hover) and no-connections empty state (localized description and New Connection action), Table Data paging (localized page-size labels and navigation tooltips), filter chips/completion popup (chips wrap; suggestions are screen-clamped and scrollable), staged-mutation feedback (failure text is available on hover), inline cell editor (cell-clipped input and temporal picker sizing), grid cell values (ellipsized with full value on hover), and row-selection gutter (selected state uses row wash/accent), Table Profile, Table DDL, and Schema Workbench modes Views, Sequences, Schema/Database, Extension, Comment, Partition and Docs export, Settings navigation/General and New Connection host/port/database/username rows were inspected at source level; those paired Input labels use the same component treatment, with no additional alignment issue established there. Files workspace root card (path, trust status/toggle, environment, multi-root chips, errors; no new layout finding; localization finding appears above), Files workspace/tree (header, empty state, actions and directory rows; localization and overflow findings appear above), Files Search (control layout, replacement preview and search result rows; fixed result-cap finding appears above), Files Migrations and Graph (empty states and statuses; localization finding appears above, Graph cap is visibly counted), Files Tasks (command controls, live output, completion output and benchmark section; output-truncation finding appears above), Agent Context card (actions, empty state and removable chips; localization and full-label findings appear above), Git tab (header, status, external-change notices, changed-file list, commit controls and diff; localization and fixed-cap findings appear above), Files activity tab strip (six-tab width and localization findings appear above), Problems panel (empty state, filters, counts, entry rows and quick fix; overflow and localization findings appear above), Query Shortcuts (trigger-hint overlap risk at minimum sidebar width; scratch button and helper text inspected), Sidebar Query History (outcome filter, empty state, entry metadata, selected details and wrapping action row; no additional layout finding), and Saved Query Library empty state, local-history entry hover behavior, and delete confirmation (warning uses available width; action row fits at 200 pt inner width) were checked; saved-query row and rename findings appear above. Query results, messages, and explain panes were also inspected; findings appear in the sections above. Welcome card height was rechecked against the native app's 800 pt minimum window width; the isolated 240 pt grid test does not establish a supported-width overflow.

The sidebar connection launcher (active-name truncation/tooltip, reserved search-icon slot, keyboard focus and New Connection action) was inspected at the 220 pt minimum sidebar width; the selector's 72 pt floor fits its 200 pt content area, so no new layout finding was established.

The New Query sidebar action (localized title/accessibility label, painted shortcut chips, click and Enter/Space activation) was inspected at the same width; the single `Ctrl+T` hint fits the available row with no code-only layout finding. The open-query list (localized empty state/header/actions, active/dirty title treatment, context actions) was also checked; long-title overflow is covered by the saved-query row finding above. The connection delete dialog (long-name confirmation copy, warning, destructive/cancel footer; body uses the shared scrollable dialog frame and action labels are localized) was inspected with no additional code-only layout finding. Settings Keybindings (filter behavior, empty-results feedback, command rows, edit/reset controls and focus/accessibility labels; no-match and narrow-row findings appear above; broader English labels appear in localization findings) and Settings Backup (provider support hint, backup/restore path inputs, wrapping action rows and inline restore warning/confirmation; no additional code-only layout defect established) were inspected at source level. Tools & Management Hub (category/card layout, search matching, filtered-empty state and content localization; no-match feedback and localization findings appear above), Schema & Data Compare (snapshot/no-diff states, schema diff and migration rows, key-aware data-diff controls/results; localization finding appears above), ER Diagram (empty-state guidance, toolbar counts, design panel and canvas viewport; localization findings above; no additional supported-width layout defect established in the design panel), and Agent panel (header mode/actions, settings disclosure/key form/actions/auto-run checkbox, provider/context chips and suggested actions, empty state, messages, activity/result rows, query approvals, retry/waiting states, composer input/badge/action row, and destructive-query confirmation dialog; result action row finding above, dialog body scrolls with sticky footer, no additional code-only layout defect established for settings/context/composer/confirmation, and English UI literals noted in localization findings) were inspected at source level.

Settings Appearance was checked at `crates/app/src/settings/settings_appearance_view.rs:11-60`: the theme choices use a wrapping row, the explanatory copy and reduce-motion checkbox follow in separate rows, and no supported-width layout defect was established. The labels and explanatory copy remain among the Settings localization findings above.

Settings Editor was checked at `crates/app/src/settings/settings_editor_view.rs:13-151`: compact font/tab controls use short rows, prediction choices wrap, and lint toggles use the shared wrapping checkbox component. No supported-width layout defect was established; section labels and explanatory copy remain among the Settings localization findings above.

Settings Data Grid was checked at `crates/app/src/settings/settings_system_view.rs:23-43`: page size uses a compact label/value row and the two table display options use the shared checkbox component. No supported-width layout defect was established; the section and option labels remain part of the Settings localization findings above.

Settings Connections was checked at `crates/app/src/settings/settings_system_view.rs:46-67`: the auto-connect and TLS preferences use the shared wrapping checkbox component and the storage note follows on its own row. No supported-width layout defect was established; the section, option labels and note remain part of the Settings localization findings above.

Settings AI Providers was checked at `crates/app/src/settings/settings_system_view.rs:70-97`: enable/auto-run choices use the shared wrapping checkbox, and provider/key status copy appears on separate rows. No supported-width layout defect was established; the section, option labels and explanatory copy remain part of the Settings localization findings above.

Settings Security was checked at `crates/app/src/settings/settings_system_view.rs:100-116`: both secret-protection options use the shared checkbox component, whose label layout wraps to the available width. No supported-width layout defect was established; the section and option labels remain part of the Settings localization findings above.

Settings Advanced was checked at `crates/app/src/settings/settings_system_view.rs:119-140`: both options use the shared checkbox component and the schema-version value appears in a separate label row. No supported-width layout defect was established; section/option labels remain in the Settings localization findings above.

Query Editor Snippets was checked at `crates/app/src/query_workbench/query_snippets_surface_view.rs:13-30`: the six insertion actions are stacked vertically in the bounded card, avoiding a long horizontal action row. No supported-width layout defect was established; the section title and snippet labels remain part of the Query Editor localization finding above.

Query Editor Parameters was checked at `crates/app/src/query_workbench/query_parameters_view.rs:13-42,44-98`: the provider-capability warning shares a fixed horizontal header with the count, and each parameter row combines a dynamic name, fixed-width input and Secret checkbox without wrapping. The long-name row risk is recorded above; helper text is on its own row.

Query Editor run/context strip was checked at `crates/app/src/query_workbench/query_context_view.rs:43-115` and `query_run_control_view.rs:24-90`: compact mode moves context to its own available-width row, hides secondary inline tools behind More, and the remaining actions use a wrapping layout. No additional code-only run-control layout defect was established; tooltip localization findings are listed above.

Query Results Chart was checked at `crates/app/src/query_workbench/query_output_panes_view.rs:40-247`: the five chart selectors use compact fixed widths inside a wrapping row, the chart gets the available width, and its point/error summary is rendered below. Empty and no-numeric-column states are explicit. No additional supported-width layout defect was established; chart copy remains part of the Query output localization findings above.

Query Explain controls were rechecked at `crates/app/src/query_workbench/query_output_actions_view.rs:35-142`: the action row wraps, raw plan text has two-axis scrolling, and the visual plan tree can scroll horizontally within the available height. No additional code-only geometry defect was established; the execution warning's English literals remain within the Query output localization finding.

Query Results Messages was checked at `crates/app/src/query_workbench/query_output_panes_view.rs:11-38`: the empty state is explicit and populated messages scroll vertically. The existing 20-message display cap is the only additional-content finding for this pane; no new layout defect was found.

Query Results Explain was checked at `crates/app/src/query_workbench/query_output_actions_view.rs:35-159`: toolbar actions wrap, the raw plan has two-axis scrolling, the plan tree has horizontal scrolling, and the no-plan/parse-failure states are explicit. The EXPLAIN ANALYZE warning and confirmation controls are separate rows. No additional code-only layout defect was established; English labels remain part of the Explain localization finding above.

Query Results History was checked at `crates/app/src/query_workbench/query_output_actions_view.rs:161-311`: the filter/header wraps, the 50-entry cap is counted against matching and total entries, and empty/no-match states are distinct. The preview's UTF-8 byte-boundary panic is recorded above; no additional layout defect was established.

Query/Table Data Export dialog was checked at `crates/app/src/query_workbench/query_dialog_surface_view.rs:112-329`: format and NULL selectors wrap, the output path input shares the row with Browse using a reserved width, path normalization and overwrite prompts use available-width labels, and Export/Cancel remain in the dialog footer. No supported-width layout defect was established.

Table Data toolbar finding was rechecked against current source at `crates/app/src/table/table_data_toolbar_surface_view.rs:59-118,171-219` and `table_data_mutation_toolbar_view.rs:38-102`: both the action/WHERE row and Save/Discard/Refresh/pagination footer remain non-wrapping, and the SQL filter still has a 240 pt minimum width. The existing P2 finding remains supported; no duplicate was added.

Table Data loading/error/empty surface was checked at `crates/app/src/table/table_data_view.rs:47-144` and `table_data_placeholder_view.rs:16-81`: loading, failure with Retry, and an empty table have distinct copy/actions; long table/error text is rendered as wrapping labels inside the content frame. No additional code-only placeholder layout finding was established.

Table Data recheck confirms the zero-row placeholder is selected only for a completed table load with zero rows; inline SQL results that happen to return zero rows remain in the result-grid path (`table_data_view.rs:85-107`). Loading/retry stays a separate no-result path. No blank-state routing defect was found.

Table Profile was rechecked at `crates/app/src/table/table_profile_surface_view.rs:11-67,176-367`, `:244-270`, and `crates/app/src/table/table_view.rs:48-56,140-141`. Its profile grid enables horizontal scrolling but explicitly disables vertical scrolling; unlike the metadata tabs, Profile is not wrapped in the shared vertical scroll surface. Each result column becomes a 48 pt row, so on tables with enough columns, later profile rows extend below the available pane and cannot be reached by vertical scrolling. **P2 — Profile rows can be inaccessible in tall tables.** The distinct empty states, page-sample label, horizontal scrolling, and full-name/type hover text otherwise look sound from code.

Table Constraints was checked at `crates/app/src/table/table_metadata_surface_view.rs:27-68,291-323` and `crates/ui/src/components/table/ui.rs:480-491`. The table clips each cell to its inner rectangle; constraint name/expression/details cells use plain labels with 220 pt / 320 pt / content-sized columns, and do not add truncation indicators or hover text. Long names and especially CHECK expressions therefore appear clipped at the initial column width, while horizontal table scrolling only moves between columns; manual column resizing is the only visible recovery. **P2 — Long constraint values are clipped without an in-cell way to inspect the full text.** The search/filter header moves the category controls to a second row below its narrow-width threshold, so no separate toolbar overflow finding was established.

Table Dependencies was checked at `crates/app/src/table/table_metadata_surface_view.rs:72-130,355-435` and `crates/ui/src/components/table/ui.rs:480-491`. Direction and kind use badges, but qualified object names and relationship details are plain labels in clipped table cells; the object-name column starts at 220 pt and neither text field has a hover path to reveal its full value. Long schema-qualified names/details are therefore truncated unless the user manually resizes the column. **P2 — Dependency object names and relationship details can be clipped without a full-text affordance.** The direction tabs and match count share the responsive metadata header; the outer pane scrolls vertically, so no separate row-access issue was found.

Table DDL was rechecked at `crates/app/src/table/table_ddl_surface_view.rs:31-108,156-238` and `table_ddl_view.rs:12-58`: toolbar actions wrap below 720 pt, the SQL editor is monospace and has a semantic label, Apply is shown only when writable/not executing and leads to confirmation, and loading/error content uses wrapping labels. No additional code-only geometry defect was established.

Table workspace tab strip was checked at `crates/app/src/table/table_workspace_surface_view.rs:123-153`: its eight views are inside a horizontal ScrollArea, with selected state applied per tab and duplicate selection suppressed. No additional code-only tab-access defect was established.

Table Data Record inspector was checked at `crates/app/src/result_grid/result_grid_view.rs:100-134` and `result_grid_record_surface_view.rs:82-145`: the right inspector is capped at 320 pt and each field preview can be 80 characters beside Inspect in a non-wrapping row, so the P2 overflow finding above applies. The separate full-record table truncates long cells and exposes the full text on hover.

Advanced Cell Inspector was checked at `crates/app/src/result_grid/result_grid_inspector_surface_view.rs:31-241`: dialog body scrolls with a sticky footer, raw/pretty/bytes values use text areas, and mode/actions remain one non-wrapping toolbar row. JSON Tree has the silent 400-line cutoff finding above; no additional layout defect was established.

Schema Object definition/data surface was checked at `crates/app/src/schema/schema_object_surface_view.rs:40-93` and `schema_object_view.rs:30-69`: breadcrumb, view tabs and Open in Query share a wrapping toolbar; data delegates to the audited Table Data surface, while SQL definition uses the shared CodeBlock with horizontal scrolling. No additional code-only layout defect was established.

Insert Row dialog was rechecked at `crates/app/src/table/table_insert_row_surface_view.rs:39-55,122-190,209-263`: the fixed 620 pt dialog scrolls its field cards, but each header remains an unbounded non-wrapping row of name/type/requirement/default and writable actions. The existing P2 header overflow finding remains supported; no duplicate was added.

Table conflict dialog was rechecked at `crates/app/src/table/table_conflict_dialog_surface.rs:27-126`: the dialog body scrolls vertically and resolution buttons wrap, but the five-column diff grid at `:56-85` still has no horizontal scroll despite full unbounded values at `:128-168`. The existing P2 wide-value access finding remains supported.

Table Pending Changes and unapplied-change confirmation were checked at `crates/app/src/table/table_mutation_dialog_surface.rs:24-208`: the Pending Changes dialog has a scrollable body and sticky Close footer; row headers and staged-value/action rows use wrapped layouts. No additional code-only layout defect was established; the direct English copy is already covered by the Table Data mutation-dialog localization finding.

Routine Workbench invocation form was checked at `crates/app/src/schema/routine_workbench_surface_view.rs:176-316` and its caller in `schema_object_view.rs:88-120`: each parameter’s metadata and input occupy separate rows, input width follows available width, and the invocation buttons are grouped in one horizontal row. I did not establish a further layout defect from source alone; narrow-window clipping or actual input alignment requires the runtime UI that this audit excludes.

### P2 — Routine source editor uses a proportional font for code

`crates/app/src/schema/routine_workbench_surface_view.rs:83-89` creates the routine source `Textarea` without its `.font(...)` override. `Textarea` applies a monospace font only when a caller sets that override (`crates/ui/src/components/input/textarea.rs:27,68-71,104-115`), so this code editor falls back to egui's default proportional text. Uneven character widths make indentation and aligned SQL/PL routines harder to scan and edit. Runtime appearance was not checked.

Routine Workbench DDL preview and source actions were also checked at `crates/app/src/schema/routine_workbench_surface_view.rs:68-174`: action buttons wrap, the DDL preview delegates to CodeBlock with horizontal scrolling, and drop confirmation is inline. No separate code-only layout bug was established in those elements.

### P2 — Schema loading message has no compact layout in the minimum-width sidebar

`crates/app/src/explorer/explorer_schema_feedback_view.rs:72-90` places a spinner, the localized loading label and a second explanatory sentence in a single `ui.horizontal` row with no wrapping or width constraint. The Explorer sidebar can be as narrow as 220 pt (`crates/app/src/app/app_types.rs:304-306`), leaving less space after the card padding; at that width the combined labels can exceed the card and be clipped. Source-only inference; runtime rendering was not checked.

Schema tree nodes were checked at `crates/app/src/explorer/explorer_schema_tree_view.rs:51-139` and `explorer_schema_node_view.rs:30-153`. Long-name truncation without hover text is already captured by the Explorer finding above; no separate tree-node layout issue was established.

Schema-node recheck confirms the active schema opens by default, inactive schemas activate when expanded or selected, and the table count is shown as a trailing badge (`explorer_schema_node_view.rs:31-89,124-149`). Long schema labels still inherit the shared truncation without full-name hover; no additional interaction or geometry defect was established.

### P2 — Tables folder cannot stay collapsed while Explorer search is active

`crates/app/src/explorer/explorer_table_folder_view.rs:30-37` forces the Tables folder open on every draw whenever `search_query` is non-empty. Clicking its row or chevron can collapse it for that frame (`:38-45`), but the next draw immediately reopens it. A user cannot keep the filtered table list collapsed while a search term remains entered. Code-derived interaction finding; runtime behavior was not checked.

Recheck confirms the folder state is forced open before its row is drawn on every filtered frame; the click handler may store a collapsed value, but it is overwritten on the next frame. This remains the concrete Explorer interaction defect for the Tables folder.

The Tables folder count, empty/match state and overflow hint were also checked at `crates/app/src/explorer/explorer_table_folder_view.rs:72-132`: counts distinguish total from filtered matches, and excess rows are reported with a count hint. No additional layout issue was established there. The child-folder state key omitting connection ID remains covered by the earlier Explorer finding.

### P2 — Same-named tables reuse Explorer detail expansion state

`crates/app/src/explorer/explorer_table_row_view.rs:59` keys the table-detail collapsing state only by table name. Its Columns, Foreign Keys and Indexes subfolders do the same (`explorer_table_details_view.rs:27,75,116`). Schema and connection identity are absent from these IDs, although the caller renders table rows under schema-specific folders (`explorer_schema_objects_view.rs:122-153`). When navigating between tables with the same name in different schemas or connections, their detail and subfolder open/closed states are reused, so expanding one can unexpectedly expand the other. Code-derived UI state finding; runtime behavior was not checked.

Explorer table rows were checked at `crates/app/src/explorer/explorer_table_row_view.rs:50-103`: selection and chevron actions are distinct, and long-name truncation without hover text is already covered by the Explorer name finding above. Context-menu copy/view/query actions were checked at `:105-231`; their English labels are included in the Explorer localization inventory. No additional row geometry issue was established.

Table-row recheck confirms a click selects the table while only the chevron toggles its detail tree; however, the persisted open-state ID contains only the table name (`explorer_table_row_view.rs:59`). Same-named tables across schemas/connections can therefore share expansion state, as recorded above. Long labels inherit the shared truncation and do not add hover text.

Explorer table detail folders (Columns, Foreign Keys, Indexes) were checked at `crates/app/src/explorer/explorer_table_details_view.rs:20-145` and shared row rendering at `explorer_tree.rs:264-333,382-425`. Column, constraint, index and FK-target names can be ellipsized with no full-value hover text; this is the same truncation issue already recorded in the Explorer name finding, so no duplicate was added. The Unicode data-type render panic is separately recorded as P1 above. No additional folder-layout defect was established.

Recheck confirms Columns shows its count and rows; Foreign Keys and Indexes also show explicit empty labels, and all three category folders are vertically nested under the selected table. Their persisted IDs still use the table name only, sharing the already-recorded cross-schema expansion-state issue. No new geometry defect was found in these subfolders.

### P2 — Explorer search does not reveal matching Views, Functions or Triggers when their folders are collapsed

`crates/app/src/explorer/explorer_schema_object_folders_view.rs:93-124,129-164,174-209` filters Views, Functions and Triggers and updates their folder counts for the active search, but calls `draw_category_folder`, which restores a closed state by default and does not open it for a non-empty query (`explorer_tree.rs:382-424`). If any of these folders was closed, matching results remain hidden until the user expands it manually. This differs from Tables, whose folder explicitly opens while a search is active (`explorer_table_folder_view.rs:30-37`). Code-derived interaction finding; runtime behavior was not checked.

Views folder count and empty/match states were checked at `crates/app/src/explorer/explorer_schema_object_folders_view.rs:93-127`; the no-match hint is present once expanded. View rows use the shared truncating tree row, covered by the existing Explorer long-name finding. No additional folder geometry issue was established.

Views-folder recheck confirms the count is based on filtered items and distinguishes “no views” from “no matching views”. Unlike Tables, it delegates expansion to the shared folder helper, so a previously closed Views folder stays closed during search and hides the matching rows until manually expanded; this is the existing collapsed-search finding above.

Functions folder and rows were checked at `crates/app/src/explorer/explorer_schema_object_folders_view.rs:129-177,310-363`: the same collapsed-search behavior applies; function labels include overload arguments, but the shared truncation issue already covers loss of those signatures. Filtering matches the function name field. No separate function-row layout issue was established.

Functions-folder recheck confirms `identity_arguments` appear in the row label and also distinguish selected overloads, while filtering still matches only the routine name. At narrow widths the shared tree row can ellipsize the signature; the existing full-name/overload discoverability finding applies. No additional function-menu layout issue was established.

Triggers folder and row were checked at `crates/app/src/explorer/explorer_schema_object_folders_view.rs:174-209,366-430`: the same collapsed-search behavior applies. Trigger labels combine name, event and enabled state in one tree label, so the shared long-name truncation finding also applies; no separate trigger-row geometry issue was established.

Trigger-row recheck confirms enabled/disabled state is part of the label, and the context menu exposes the corresponding enable/disable action only when supported; otherwise it shows a disabled action with the capability reason (`explorer_schema_object_folders_view.rs:366-430`, `explorer_schema_object_row_view.rs:108-125`). The label still inherits shared ellipsis without full hover text, and a closed Triggers folder stays closed during search. No additional row-layout defect was established.

Explorer search/filter toolbar was checked at `crates/app/src/explorer/explorer_toolbar_view.rs:19-145`: search width reserves the filter and refresh buttons with an 80 pt lower bound; the filter popup has a bounded 180–204 pt width and explicit active-state dot; the empty-connection state offers a localized New Connection action. No separate code-only layout defect was established. The popup's English labels are already listed in the localization inventory.

Explorer connection row and its open-state hints were checked at `crates/app/src/explorer/explorer_connection_row_view.rs:73-152` and `explorer_connection_node_view.rs:66-91`. The failed/disconnected/connecting states are distinct; hint rows expose the full text on hover, including long connection errors. Name truncation without hover and the incorrect non-PostgreSQL `SQLITE` badge are already recorded above. No additional code-only layout defect was established for these states.

Recheck confirms connection status is communicated by both the dot color and `ERR`/engine badge, but the engine helper maps every non-PostgreSQL driver to `SQLITE`; the shared tree row truncates long labels without attaching the full name as hover text. Both existing Explorer findings remain applicable; no new action-row defect was found.

Explorer Database node was checked at `crates/app/src/explorer/explorer_database_node_view.rs:25-112` and its caller at `explorer_schema_tree_view.rs:51-69`: it defaults open, scopes its expansion state by connection and database, and offers refresh/copy actions through its context menu. Long database names use the already-recorded shared truncation behavior. No additional code-only layout issue was established.

New Connection SSL/TLS selector and guidance were rechecked at `crates/app/src/connection/form_fields.rs:253-311`: the four-mode SegmentedTabs and explanatory text are placed in the right half of the fixed 820 pt dialog, with guidance laid out to that cell width. No additional width/overflow issue was established. The Password versus SSL label-to-control 2 pt vertical offset and hardcoded English SSL mode names remain covered by the existing findings above.

New Connection SSH Bastion inputs were rechecked at `crates/app/src/connection/advanced_panels.rs:208-345,367-390`: Host/Port/User/Key use fixed proportional columns (38/14/20/28), with the key path and Browse control split within the reserved key column. A focused recheck found the localized Browse button can exceed its hard-coded 68 pt width estimate; that narrow-column risk is logged below. The SSH private-key label's 2 pt gap mismatch against the integrated Input labels is already covered by the New Connection alignment finding.

New Connection Cloud Presets/URI importer was checked at `crates/app/src/connection/advanced_panels.rs:34-141`: the preset selector and apply button share a 260 pt plus intrinsic-width row; auth choice and warning share the next row; the URI input and guidance use the panel width. At the configured dialog width, no separate code-only overflow/alignment defect was established. English “None (manual)” and auth-tab labels remain covered by the existing localization finding.

New Connection custom TLS certificate fields were checked at `crates/app/src/connection/advanced_panels.rs:144-188`: the panel appears only for Verify CA/Verify Full, the root CA input uses full panel width, and client cert/key share an equal-width row with the standard Input label treatment. No additional code-only alignment or overflow defect was established.

New Connection Tags & Metadata panel was checked at `crates/app/src/connection/advanced_panels.rs:341-360` and its PostgreSQL/SQLite callers in `connection/view.rs:449,513`: it uses the shared collapsible card and one full-width Input with the standard integrated label. No additional code-only alignment or width defect was established.

New Connection Environment/Safety row was rechecked at `crates/app/src/connection/form_fields.rs:93-140`: both cells share the `labeled_cell` 2 pt gap; the Safety cell uses the Checkbox component that wraps labels to its available width, with SQLite-only Create-if-missing and Production-only guidance. The environment option labels' English localization finding remains above. No additional code-only row-overflow finding was established.

New Connection Server & Credentials rows were checked at `crates/app/src/connection/form_fields.rs:144-251`: Host/Port use a 68/32 split, Database/Username split evenly, and all four controls use the shared Input label renderer. This row set does not add a label-gap inconsistency; the existing gap finding is limited to Name/Group, Password/SSL, and SSH Key. No separate code-only width defect was established.

New Connection engine picker was checked at `crates/app/src/connection/view.rs:227-273` with shared Select option/menu rendering at `crates/ui/src/components/select/ui/option.rs:18-91` and `select.rs:459-515`: the field fills the dialog width; the dropdown clamps to screen bounds, scrolls long option lists, and marks unavailable engines disabled. Long option descriptions are ellipsized only if screen width forces the menu clamp; provider names precede the descriptions. No additional code-only layout defect was established.

New Connection SQLite database-file input and Browse row were checked at `crates/app/src/connection/view.rs:452-515` and `connection/layout.rs:18-24`: the path input gets the remaining width with a 120 pt floor, Browse is fixed at 110 pt, and its 20 pt top offset aligns it with the labeled input control. Within the configured 820 pt dialog, no additional code-only overflow or alignment defect was established; narrower-screen rendering was not verified.

### P2 — Connection test marks pending authentication as failed

`crates/app/src/connection/view.rs:104-106` refreshes diagnostics immediately when Test starts, passing `auth_ok=false` and the `Authentication pending` message. `connection_diagnostics.rs:254-266` stores that as an unsuccessful Auth stage, and the strip renders every `stage.ok == false` as a red `FAIL` (`connection/view.rs:321-336`). While the request is still running, the dialog therefore shows authentication failure beside its Testing status. Source-derived state-display defect; runtime rendering was not checked.

### P2 — Save/Update remains enabled while a connection save is pending

`crates/app/src/connection/view.rs:409-423` renders Save/Update without `.enabled(...)` or a loading state, including while `is_saving` is true. Its click handler dispatches another save, and `dispatch_connection_command` has no pending-request guard (`:68-88`); `build_connection_command` creates a new `CreateConnection` or `UpdateConnection` request for each click (`connection/logic.rs:93-112`). A second click during the visible Saving state can therefore enqueue a duplicate save request. Code-derived interaction defect; runtime behavior was not checked.

### P2 — Discard confirmation does not cancel a pending connection save

While Save is pending, Cancel remains enabled (`crates/app/src/connection/view.rs:426-433`). For a dirty draft, it opens a confirmation that promises closing will discard edits (`:127-135,193-212`), but `close_connection_dialog` only cancels a pending Test and does not cancel Save (`:137-146`). Closing clears the pending UI request (`:189-191`) while the already dispatched `CreateConnection`/`UpdateConnection` can still complete. The user can confirm discard and still have the connection changes persisted. Code-derived interaction/state mismatch; runtime behavior was not checked.

### P2 — Connection form stays editable after Save captures the draft

`dispatch_connection_command(true)` clones the current draft into the save command (`crates/app/src/connection/view.rs:74-80`), but the form continues rendering its editable fields while `PendingConnectionOperation::Save` is active (`:148-175,224-280`; the only pending-state check is in the footer). If the user changes a field while the button says Saving, that edit is not in the already dispatched command; successful completion closes the dialog (`runtime/operation_events.rs:508-510`), dropping the later edit without a discard prompt. Code-derived interaction/state defect; runtime behavior was not checked.

### P2 — Connection test diagnostics permanently truncate per-stage messages

`crates/app/src/connection/view.rs:303-349` gives the diagnostics console a fixed five-row height and renders each stage as one `.truncate()` label (`:321-336`). The row response is discarded, with no hover text, copy action or detail view for the full `stage.message`; auth failures can carry the runtime's real failure reason (`connection/logic.rs:139-157`). Long server/TLS/auth diagnostics are therefore not fully readable in the persistent console after the transient error toast is gone. Code-derived finding; runtime rendering was not checked.

The diagnostics strip and footer were checked at `crates/app/src/connection/view.rs:298-410`: fixed height prevents form rows shifting while tests run, and footer actions remain separate. No additional footer layout defect was established.

New Connection footer actions were checked at `crates/app/src/connection/view.rs:353-436`: Test/Cancel Test and status feedback stay left; Save/Update and Cancel are right-aligned in the dialog footer. At the configured 820 pt width, no additional code-only button-row overflow was established. The diagnostics text truncation is captured by the P2 finding above.

### P2 — New Connection discard confirmation bypasses localization

`crates/app/src/connection/view.rs:197-205` supplies the discard title, warning text, and both action labels as English literals to `AlertDialog`. When a user tries to close a dirty connection form in the Vietnamese UI, this destructive confirmation remains in English. Code-derived localization finding; runtime locale rendering was not checked.

The discard flow was checked at `crates/app/src/connection/view.rs:127-139,194-218`: the form stays open until the user chooses Discard, while Keep Editing clears only the confirmation flag. No additional code-only layout defect was established for this dialog.

New Connection SSH Profile controls were checked at `crates/app/src/connection/advanced_panels.rs:294-336`: Save Profile and Use Profile share a horizontal row; the Select is fixed at 220 pt, and its selected text is ellipsized with a hover tooltip exposing the full profile name (`crates/ui/src/components/select/ui/select.rs:325-338`). No additional code-only truncation or width issue was established at the configured dialog width.

Connection deletion confirmation was checked at `crates/app/src/connection/delete_dialog.rs:21-76`: it uses a 420 pt dialog, includes the selected connection name and an undo warning, and right-aligns destructive Delete and Cancel actions. Dynamic confirmation text uses wrapping labels. No additional code-only layout defect was established.

Workspace Query document tabs were checked at `crates/app/src/workspace/workspace_tabs_surface_view.rs:216-410` and shared tab rendering at `crates/ui/src/components/tabs/document_tab.rs:80-120`: the strip scrolls horizontally, active-document changes request scrolling into view, titles truncate with full-title hover text, and dirty/running states have separate indicators. No additional code-only tab geometry defect was established.

### P2 — New Query (+) disappears beyond the tab viewport

`crates/app/src/workspace/workspace_tabs_surface_view.rs:90-143` places the New Query button after all document and workspace tabs inside the same horizontal ScrollArea. The shared ScrollArea hides scrollbars unconditionally (`crates/ui/src/components/scroll_area/ui.rs:74-76`), and the plus button is not pinned outside the scrolling content. When the tab strip exceeds the pane width, the button moves offscreen without a visible scrollbar or persistent affordance; users must discover horizontal scrolling or use the keyboard shortcut. Code-derived risk; runtime discoverability was not checked.

Query Editor context selector and Run/Stop control were rechecked at `crates/app/src/query_workbench/query_context_view.rs:43-115,225-261` and `query_run_control_view.rs:24-90`: the context chip shows the full connection/schema on hover, uses compact mode below 860 pt, and the toolbar row wraps; running state changes the control to Stop or a provider-cancel status with elapsed time. No additional code-only layout defect was established; existing hardcoded tooltip localization is already recorded.

### P2 — Opening Query Find does not focus its search input

The Find shortcut only sets `editor_search_open = true` (`crates/app/src/query_workbench/events_query_dispatch.rs:141-143`), and the Query Actions entry does the same (`query_actions_view.rs:84-86`). The overlay's Search `Input` does not request focus (`query_search_view.rs:35-40`); `Input` defaults `auto_focus` to false (`crates/ui/src/components/input/text.rs:47-64`). Thus opening Find leaves the SQL editor's prior focus in place, so typing immediately after Ctrl+F can modify SQL instead of the search query until the user clicks the field. Code-derived interaction defect; runtime keyboard focus was not checked.

### P2 — Query Find navigation buttons stay enabled with no matches

In the active overlay, `crates/app/src/query_workbench/query_search_view.rs:50-96` displays `0/0` when the search has no matches but renders Previous and Next as ordinary enabled buttons. Their handlers call `prev_match`/`next_match`, which return no range for an empty match list, so the visible controls do nothing. Code-derived empty-result interaction defect; runtime interaction was not checked.

### P2 — Query Find advertises Enter shortcuts that have no navigation handler

The active overlay labels Previous/Next with `Shift+Enter`/`Enter` (`crates/app/src/query_workbench/query_search_view.rs:77-93`), but this surface only calls `prev_match`/`next_match` from button clicks. The query keyboard dispatcher handles opening Find and Escape, but has no find-next/find-previous command or Enter branch (`events_query_dispatch.rs:141-143,241-257`); the repository search found no such action elsewhere. Pressing the advertised keys therefore does not navigate results. Code-derived keyboard interaction defect; runtime behavior was not checked.

### P2 — Query Find matches are not refreshed when the SQL buffer changes

The active Find overlay calls `doc.search.update_matches` when the search text changes (`crates/app/src/query_workbench/query_search_view.rs:41-47`), but ordinary SQL edits only reanalyze and mark the document dirty (`query_editor_surface_view.rs:198-202`) without updating `doc.search`. If the user edits the SQL while Find remains open, the count and `prev_match`/`next_match` use stored ranges from the old buffer (`query_search_view.rs:50-100`), so navigation can target stale positions or omit new matches until the search term changes. Code-derived interaction/state defect; runtime behavior was not checked.

### P2 — Query Find state is not synchronized when switching documents

The overlay query/open flag live on shared `QueryEditorState` (`crates/app/src/query_workbench/query_editor_state.rs:5-8`), while matches live on each active `QueryDocument` and are only refreshed when the shared input changes (`query_search_view.rs:35-47`). Switching query tabs changes the active document and syncs cursor/selection, without refreshing search (`workspace_tabs_surface_view.rs:390-392`, `query_documents.rs:96-106`). If Find stays open across a tab switch, its query is retained but the new document's counter/navigation can still use an empty or old match list. Code-derived interaction/state defect; runtime behavior was not checked.

### P2 — Query Find popup can overlap the right-docked results pane

`crates/app/src/query_workbench/query_search_view.rs:16-34` positions a 320 pt Find popup inside `query_editor_rect`, but does not constrain the `FloatingPopup` to that rect. The editor can be 280 pt wide in the right-docked layout (`query_layout_surface_view.rs:82-85`, noted by the editor-pane finding above); the popup's 320 pt content plus horizontal frame margin therefore extends past the editor edge and can cover the adjacent results pane. Code-derived overlap risk; runtime rendering was not checked.

### P2 — Query actions popover can hide lower actions in a short window

`crates/app/src/query_workbench/query_actions_surface_view.rs:36-66,87-191` renders eight Run actions plus editor controls, prediction settings, an egress note, and folder controls as one vertical content column with no ScrollArea or max-height. It is placed below the More button and only constrained to the content rectangle (`crates/ui/src/components/overlay/ui.rs:149-176`). The native window supports a 560 pt minimum height (`crates/native-app/src/main.rs:453-455`); after the shell and toolbar consume vertical space, the popover's long menu can extend past the visible area, leaving its final actions unreachable. Code-derived risk; runtime clipping was not checked.

Recheck at the current source confirms the menu still has no internal scrolling or height limit (`query_actions_surface_view.rs:36-66`); the clipping/accessibility risk remains applicable. Its prediction controls and folder input/button are grouped into fixed horizontal rows (`query_actions_surface_view.rs:145-189`), but their current widths do not establish a separate overflow finding from code alone.

Query Editor row-limit picker was checked at `crates/app/src/query_workbench/query_context_view.rs:148-186`: four localized cap choices use a 108 pt Select with a full tooltip, placed in a left-to-right trailing group to preserve label/chevron order within the wrapping toolbar. The shared Select truncates its trigger text with a full-text hover and constrains/scrolls the option menu. No additional code-only width or layout defect was established.

Query Editor inline Explain/Format controls were checked at `crates/app/src/query_workbench/query_context_view.rs:50-55,63-89,118-140`: they appear only in the >=860 pt wide mode and are suppressed while a query is running; `horizontal_wrapped` provides a fallback for the full action strip. At the threshold, the context chip is budgeted `available_width - 560` while the run/tools/more/cap controls occupy the reserved remainder. No additional code-only geometry defect was established; English labels/tooltips remain covered by the Query Editor localization finding.

Welcome first-entry surface was rechecked at `crates/app/src/shell/welcome/welcome_surface_view.rs:81-177,180-275` with Vietnamese card copy in `crates/ui/locales/vi.yml:427-440`: the page scrolls vertically, the action grid switches between 4/2/1 columns based on available width, and card descriptions wrap within the text region. No additional code-derived landing-card geometry defect was established at the supported main-pane width; this remains source-only evidence.

### P2 — Schema Workbench Constraint Designer fields overflow narrow cards

`crates/app/src/schema/schema_workbench_form.rs:554-576,583-609` fixes the Target Table/Columns CSV row at 200+280 pt and Check Expression at 500 pt. These controls are rendered inside the main-pane definition card, whose width follows the available content width; at a narrow pane, the row and expression input can exceed it. FK reference-row overflow is already recorded separately above. There is no width adaptation for these fields. Code-derived risk; runtime rendering was not checked.

Schema Workbench Constraint Designer was checked at `crates/app/src/schema/schema_workbench_form.rs:525-647`. The ON DELETE/ON UPDATE row uses two fixed 180 pt selects; no separate alignment defect was established from code. Runtime layout was not checked.

Schema Workbench Table Designer was rechecked at `crates/app/src/schema/schema_workbench_form.rs:648-846`: the fixed editor-row width and heading/control spacing risks already recorded above are present. View Query Designer (`:411-459`) uses `horizontal_wrapped` for its preset actions and a multiline Textarea with five minimum rows; no additional code-only layout defect was established for this subfeature.

### P2 — Schema Workbench Type Designer input exceeds narrow definition card

`crates/app/src/schema/schema_workbench_form.rs:373-408` fixes Enum Values CSV at 520 pt, while `schema_workbench_surface_view.rs:120-124` constrains the definition card to the available pane width (up to 720 pt). At the supported 800 pt minimum window, the editor pane can be narrower after shell/sidebar space, so the input can exceed the card. The preset toolbar above also uses a non-wrapping `horizontal` row; its title and two preset buttons have no narrow-width fallback. Code-derived layout risk; runtime rendering was not checked.

Schema Workbench Sequence Designer (`crates/app/src/schema/schema_workbench_form.rs:328-370`) was checked: Start/Increment use 160 pt fields in a shared row with the Cycle checkbox, and the preset header uses a single reset button. At the supported minimum shell width, these widths do not establish a separate overflow finding from source alone; no label/control gap mismatch was found. Runtime layout was not checked.

Schema Workbench Schema/Database mode was rechecked at `crates/app/src/schema/schema_workbench_form.rs:112-115,221-240,868-901`: the explanatory label can wrap naturally, CASCADE uses the shared checkbox, and the create/drop planning actions sit in a wrapping action row. The shared DDL Preview toolbar at `:868-901` is a separate non-wrapping row; its P2 overflow finding above applies to this mode too. No additional Schema/Database-specific geometry defect was established; the English UI copy is covered by the existing localization finding.

Schema Workbench Extension mode was rechecked at `crates/app/src/schema/schema_workbench_form.rs:116-122,868-901`: the optional schema field is 220 pt and sits vertically with a wrapping checkbox; Plan actions use the shared wrapping row. The shared DDL Preview toolbar at `:868-901` remains non-wrapping, so its existing P2 overflow finding also applies here. No additional Extension-specific geometry defect was established; its English copy is covered by the existing localization finding. Runtime rendering was not checked.

### P2 — Schema Workbench Comment text cannot be edited as multiline text

`crates/app/src/schema/schema_workbench_form.rs:130-133` renders Comment text with the single-line `Input` component; its implementation calls `TextEdit::singleline` (`crates/ui/src/components/input/text.rs:174-180`). Long comments therefore cannot be composed or reviewed with line breaks in the form. The form already uses a `Textarea` component for SQL/body editors. Code-derived UI limitation; runtime rendering was not checked.

Comment mode recheck at `crates/app/src/schema/schema_workbench_form.rs:126-133` confirms Parent is a compact single-line reference and Comment text is still single-line; the shared wrapping Plan actions and shared DDL Preview overflow finding also apply. No additional geometry issue was established.

Schema Workbench Partition mode was rechecked at `crates/app/src/schema/schema_workbench_form.rs:135-145,868-901`: Parent table uses a 180 pt field in a short row, and the 360 pt FOR VALUES field is below it. These widths do not establish a separate overflow or alignment defect at the supported minimum shell width. The shared DDL Preview toolbar at `:868-901` is non-wrapping, so its existing P2 overflow finding applies to this mode too; English labels remain covered by the localization finding. Runtime rendering was not checked.

### P2 — Schema Compare mixes Vietnamese controls with untranslated English copy

The Vietnamese locale defines the primary `compare.*` actions (`crates/ui/locales/vi.yml:407-418`), but `crates/app/src/schema/schema_compare_view.rs:29-38,185-225,452-490` still renders the sidebar instructions, diff category/summary labels, and data comparison labels as English literals. The result page therefore changes language within the same workflow. Code-derived localization defect; runtime rendering was not checked.

### P2 — Schema Compare result values can run past the viewport

`crates/app/src/schema/schema_compare_view.rs:345-379,518-573,576-585` renders migration operation SQL beside its risk badge and data-diff row keys inside horizontal rows, with sync SQL in the vertical result body. The enclosing `ScrollArea` is vertical-only (`crates/ui/src/components/scroll_area/ui.rs:27-30`); there is no horizontal scroll or full-value hover on these labels. Long unbroken key values or operation SQL can extend beyond the visible pane, hiding their endings. Code-derived clipping risk; runtime rendering was not checked.

Schema Compare snapshot sidebar and Data Compare form were checked at `crates/app/src/schema/schema_compare_view.rs:24-89,452-535`: snapshot metadata is shown below the actions; target/schema/table/key inputs are stacked vertically, and the short result filters share one horizontal row. No separate control-row overflow was established; result-value clipping is tracked above. Runtime rendering was not checked.
Schema Compare result-state recheck at `crates/app/src/schema/schema_compare_view.rs:109-177,270-281` confirms separate no-diff and identical-schema messages, with populated results in a vertical ScrollArea. Long migration/data values still match the clipping finding above; no additional code-only result-layout issue was established.
Data Compare results were rechecked at `crates/app/src/schema/schema_compare_view.rs:498-590`: counts and sample-window text precede the four short filters, row diffs show key/state, and sync SQL is rendered as plain labels. The form fields stack vertically; no new control overflow was established. The long key/SQL clipping risk is already covered by Schema Compare result values above.

### P2 — Monitoring workload filter exceeds the minimum sidebar width

`crates/app/src/monitoring/monitoring_workload_view.rs:108-123` places a 260 pt SearchInput beside the “Filter” label in a fixed horizontal row. The sidebar supports a 220 pt minimum (`crates/app/src/app/app_types.rs:305`), and its scroll body constrains content to the visible sidebar width (`crates/app/src/shell/sidebar/sidebar_view.rs:58-66`). At that supported width, the filter row cannot fit and can extend beyond the content/clip. The sort/reset toolbar above already wraps. Code-derived layout risk; runtime rendering was not checked.

### P2 — Monitoring labels and guidance remain English in the Vietnamese UI

`crates/app/src/monitoring/monitoring_activity_view.rs:22-23`, `monitoring_header_view.rs:24-54`, `monitoring_sessions_view.rs:39-200`, and `monitoring_snapshot_view.rs:20-207` render section headings, state guidance, session controls, health findings and server statistics as English literals. `crates/ui/locales/vi.yml` has no Monitoring locale section, so the feature remains English while adjacent translated surfaces use Vietnamese. Code-derived localization defect; runtime rendering was not checked.

New Connection validation layout was rechecked at `crates/app/src/connection/form_fields.rs:47-70` and `connection/view.rs:474-485`: required-field errors are attached to the corresponding Input inside its top-aligned `form_row` cell, so they expand that cell below the control without shifting the neighboring control's top edge. No additional validation-state alignment defect was established from code; the existing 2 pt label/control gap mismatch remains.

Explorer connection context menu was checked at `crates/app/src/explorer/explorer_connection_row_view.rs:146-185`: connected rows expose Disconnect/Reconnect/Refresh Schema, while disconnected rows expose Connect; menu actions close the popup after selection. The state-specific options do not establish a new UI defect. English menu labels are covered by the existing Explorer localization inventory; runtime behavior was not checked.

Monitoring Sessions (`crates/app/src/monitoring/monitoring_sessions_view.rs:31-102,115-200`) was checked: the active-query control uses the shared wrapping checkbox, per-session status badges use `horizontal_wrapped`, and Open SQL/Cancel/Terminate actions wrap to the sidebar width. Query previews are shortened but have an Open SQL action for the full statement. No additional code-only layout defect was established; runtime rendering was not checked.
Monitoring Sessions recheck at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` confirms the non-Explorer sidebar content is inside a vertical ScrollArea (`crates/app/src/shell/sidebar/sidebar_view.rs:51-69`); active-only empty state is distinct, idle-in-transaction rows show a cap hint, and session actions wrap (`monitoring_sessions_view.rs:31-200`). No additional session-list geometry issue was established; runtime rendering was not checked.

Monitoring Top Queries cards (`crates/app/src/monitoring/monitoring_workload_view.rs:127-183`) were checked: the sort/reset controls wrap; each statement shows metrics, metadata, a shortened SQL preview, and an Open SQL action. No separate card-layout defect was established from code; the 260 pt workload filter overflow is recorded above. Runtime rendering was not checked.
Monitoring workload recheck at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` confirms a no-match message and a visible “showing N of M” hint after the 40-row cap (`monitoring_workload_view.rs:34-61`); statement previews shorten at 160 characters with an Open SQL action (`:127-183`). The sort/reset row wraps. The fixed 260 pt filter beside its label still exceeds the 220 pt minimum sidebar; no additional card issue was proven from code. Runtime rendering was not checked.
Monitoring Health & Server Stats were rechecked at `crates/app/src/monitoring/monitoring_snapshot_view.rs:14-35,37-101,103-211`: health titles wrap, and finding/lock/relation-size caps each show a remaining-count hint; server and local metrics are rendered as flowing labels inside the vertically scrollable sidebar. No additional supported-width layout defect was established from code. Runtime rendering was not checked.
Monitoring Header/Refresh was rechecked at `crates/app/src/monitoring/monitoring_header_view.rs:19-68` and `monitoring_surface_view.rs:26-52`: status, auto-refresh and conditional Refresh use a wrapping row; connection guidance and poll errors have separate rows. The source test `monitoring_header_view_tests.rs` covers 220/260 pt widths, but was not run in this code-only audit. No additional header geometry issue was established; English labels remain covered by the localization finding.

Monitoring destructive confirmations (`crates/app/src/monitoring/monitoring_confirmation_view.rs:62-220`) were checked: dialogs use a 460 pt body with contextual session details, warnings are rendered in the body, and destructive/keep-running controls sit in the footer. At the native 800 pt minimum window, these widths do not establish a separate geometry defect; Monitoring English copy is covered by the localization finding above. Runtime rendering was not checked.
Confirmation dialog recheck at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` confirms terminate/cancel include session context, long query text is shortened to 120 characters, maintenance/reset warnings are in the dialog body, and controls use the shared footer. No additional geometry defect was established from source; runtime rendering was not checked.

### P2 — Security RLS action rows overflow the minimum-width sidebar

`crates/app/src/security/security_rls_view.rs:50-77,117-154,159-215` puts five table-level actions (Inspect, Enable, Disable, Force, No Force), the two policy-card actions, and the two preview actions in non-wrapping horizontal rows. Security is rendered inside the sidebar activity body, whose minimum width is 220 pt (`crates/app/src/app/app_types.rs:305`) and whose content is clipped to the visible width (`crates/app/src/shell/sidebar/sidebar_view.rs:58-66`). These button groups cannot fit that width, so controls can extend beyond the viewport. Code-derived layout risk; runtime rendering was not checked.

### P2 — Security RLS Apply button accepts clicks before confirmation

`crates/app/src/security/security_rls_view.rs:216-239` renders Apply preview SQL as an enabled button whenever preview SQL exists, regardless of `security_rls_confirm_apply`. The click handler then rejects the action and shows “Confirm RLS apply checkbox first” (`crates/app/src/security/security_activity_view.rs:311-315`). Users can click the primary action before satisfying the visible confirmation, then receive an error instead of seeing the button disabled until the checkbox is checked. Code-derived interaction defect; runtime rendering was not checked.

RLS recheck at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` confirms the five table controls, policy Drop/Load actions, and Create/Alter preview controls remain in non-wrapping rows (`security_rls_view.rs:50-77,117-154,159-215`); Apply preview SQL is also not gated visually by the confirmation checkbox (`:216-239`). The existing overflow and enabled-looking Apply findings both remain supported. No additional RLS layout defect was established from code; runtime rendering was not checked.

### P2 — Security role detail action rows overflow the minimum-width sidebar

`crates/app/src/security/security_role_details_view.rs:170-187,239-282,287-315` places membership/privilege text beside Revoke buttons and four privilege-object selectors in non-wrapping horizontal rows. Role details render in the Security sidebar (`security_surface_view.rs:60-82`), whose minimum width is 220 pt (`crates/app/src/app/app_types.rs:305`). Long role/object labels and the four-button selector can exceed the available content width and push actions beyond the viewport. Code-derived layout risk; runtime rendering was not checked.

Role Details recheck at `crates/app/src/security/security_role_details_view.rs:25-315` confirms the action-row overflow finding and the empty-field no-op buttons above; attributes/grant-kind controls wrap, while membership and privilege rows do not. No additional geometry issue was established. Runtime rendering was not checked.

### P2 — Security Role Details shows enabled-looking actions for empty inputs

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, `security_role_details_view.rs:129-148,189-202` renders Update password and Grant membership without disabling either button, then emits an action only when the associated field is non-empty. Both fields initialize empty (`security_state.rs:84-85`), so users can click an active-looking button and receive no visible response. **P2 — Empty role-detail actions appear enabled but do nothing.** Code-derived; runtime interaction was not checked.

### P2 — Security role rows cannot fit role names, badges and actions in the sidebar

`crates/app/src/security/security_roles_view.rs:54-107` renders each role button, up to five capability badges, and Drop in one non-wrapping horizontal row. The list is in the same 220 pt-minimum Security sidebar, so roles with several attributes can push the Drop action and trailing badges beyond the visible content. No compact/overflow treatment is provided. Code-derived layout risk; runtime rendering was not checked.

Security destructive confirmations (`crates/app/src/security/security_confirmation_view.rs:16-78`) were checked: drop-role and pending-change prompts share a 420 pt dialog, body text wraps in its label, footer exposes destructive Confirm and Cancel, and closing the dialog maps to cancel. No separate geometry defect was established at the supported window width; English copy is part of the Security localization gap. Runtime rendering was not checked.

Security confirmation recheck at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` confirms only one dialog is chosen at a time (drop-role takes precedence), both prompts share a wrapping body and destructive Confirm/Cancel footer, and closing maps to cancel (`security_confirmation_view.rs:20-80`). No new geometry defect was established; runtime rendering was not checked.

Security disconnected/unsupported states (`crates/app/src/security/security_surface_view.rs:27-39`) show explicit guidance and return before drawing the management controls. No separate empty-state geometry defect was established; these English notices are covered by the Security localization gap. Runtime state transitions were not checked.
Security activity and Roles were rechecked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`: disconnected and non-PostgreSQL states return guidance before controls (`security_surface_view.rs:27-39`); the empty role list prompts Refresh (`security_roles_view.rs:34-51`), while populated role rows use a non-wrapping layout matching the existing P2 finding (`:54-107`). The create-role field/checkbox/button stack vertically. No additional geometry defect was established. Runtime rendering was not checked.

### P2 — Command Palette controls and keyboard help remain English

`crates/app/src/palette/palette_surface_view.rs:38-40,53-58,73-80,109-115` hardcodes the search placeholder, empty-result state and keyboard footer; `crates/app/src/app/app_types.rs:184-193` hardcodes all six scope-chip labels. No Palette locale group exists in `crates/ui/locales/vi.yml`, so these controls remain English in the Vietnamese UI. The scope chips wrap and results scroll within a 320 pt cap; no separate geometry issue was established. Code-derived localization defect; runtime rendering was not checked.

### P2 — Command Palette keyboard selection can move outside the visible results

`crates/app/src/palette/palette_surface_view.rs:61-70,87-105` changes the selected index on ArrowUp/ArrowDown and then paints the result list in a 320 pt `ScrollArea`, but never scrolls the selected row into view. `CommandItem::show` only allocates and paints its row (`crates/ui/src/components/command/ui.rs:149-181`) and does not request scrolling. With enough results, keyboard selection can move below the viewport while Enter still activates that hidden index, leaving no visible cue for what will open. Code-derived interaction defect; runtime behavior was not checked.

Component Gallery shell (`crates/app/src/component_gallery/component_gallery_view.rs:327-444`) was checked: the category rail has a fixed 196 pt width with vertically stacked navigation, while the detail column has its own bounded vertical ScrollArea and aligned header/body gutters. At the supported minimum shell width, this source does not establish an additional shell-level clipping defect. Category specimen layouts were not audited in this pass; runtime rendering was not checked.

Component Gallery Buttons specimen (`crates/app/src/component_gallery/component_gallery_surfaces.rs:9-137`) was checked: variant, size, icon and loading-state samples use `horizontal_wrapped` inside a full-width card. No code-only overflow defect was established for this category; runtime visual states were not checked.

Component Gallery Badges specimen (`crates/app/src/component_gallery/component_gallery_surfaces.rs:137-169`) was checked: execution labels and badges share a full-width card using `horizontal_wrapped`, so narrower detail columns can reflow the samples. No code-only layout defect was established for this category; runtime visual verification was not performed.

Component Gallery Inputs specimen (`crates/app/src/component_gallery/component_gallery_inputs.rs:111-137,255-280`) was checked: connection fields use a two-column ResponsiveGrid with 280 pt minimum cells, and action buttons switch to a vertical stack below 520 pt. This category does not reproduce the manual/integrated label-gap mismatch from New Connection; no additional code-only alignment defect was established. Runtime visual states were not checked.

### P2 — Component Gallery Selection specimen keeps three narrow columns at every width

`crates/app/src/component_gallery/component_gallery_inputs.rs:344-425` uses `ui.columns(3, ...)` for checkboxes, switches/radios, and Select/Slider samples, so each column receives one third of the detail card regardless of available width. The detail pane is already reduced by the 196 pt category rail; at the supported minimum window, labels and select controls can be squeezed into very narrow columns. Later panels in the same category use a 320 pt-minimum `ResponsiveGrid` (`:414-434`), but this first block has no reflow. Code-derived narrow-width risk; runtime rendering was not checked.

Component Gallery Cards specimen (`crates/app/src/component_gallery/component_gallery_surfaces.rs:177-211`) uses `ResponsiveGrid` with a 240 pt minimum cell width and caps columns at two unless the available width can support four; narrow layouts can reduce to one cell. Metric cards use minimum height and allow trend labels to wrap. No additional code-only layout defect was established; runtime rendering was not checked.

### P2 — Component Gallery alert samples stay in two columns at narrow widths

`crates/app/src/component_gallery/component_gallery_feedback.rs:20-92` renders the success, warning, error, and info Alert samples in fixed `ui.columns(2, ...)` columns with long titles and descriptions. The Gallery detail pane already shares the workspace with the 196 pt category rail, so at a narrow window each alert card gets a small fraction of the available width and the copy can stack into cramped multi-line blocks. No breakpoint or single-column fallback exists. Code-derived narrow-width risk; runtime rendering was not checked.

Component Gallery Layout specimen (`crates/app/src/component_gallery/component_gallery_surfaces.rs:223-242`) was checked: the 16:9 region derives height from the card's available width, and the two short labels around a vertical Separator share a horizontal row. No supported-width clipping issue was established from code; runtime rendering was not checked.

Component Gallery Feedback section (`crates/app/src/component_gallery/component_gallery_feedback.rs:100-146`) uses a 300 pt-minimum ResponsiveGrid for progress samples; narrower panes reduce the number of columns. No separate layout defect was established for these samples from code. Runtime animation and toast visuals were not checked.

Component Gallery Overlays specimen (`crates/app/src/component_gallery/component_gallery_overlays.rs:18-279`) was checked: trigger samples wrap, popover/menu/dialog/sheet/alert-dialog use shared overlay components, and the command primitive card is capped at 520 pt. No separate clipping defect was established from the call sites; actual popup placement and dismissal behavior require runtime verification and were not checked.

### P2 — Component Gallery tab specimens overflow the narrow detail column

`crates/app/src/component_gallery/component_gallery_feedback.rs:473-501` shows four long labels in both SegmentedTabs and UnderlineTabs. The shared tab layout measures all labels and places them in a single non-wrapping `ui.horizontal` row (`crates/ui/src/components/tabs/layout.rs:12-30`); the Gallery detail pane is reduced by its 196 pt category rail and neither specimen adds horizontal scrolling. At narrow supported widths, trailing tabs can be clipped or inaccessible. Code-derived layout risk; runtime rendering was not checked.

### P2 — Component Gallery table exceeds its detail pane without horizontal scrolling

`crates/app/src/component_gallery/component_gallery_overlays.rs:359-403,439-455,472-495` fixes the toolbar search to 260 pt while also placing count/export/refresh controls in one horizontal row, then defines five fixed table columns totaling 580 pt plus a flexible Table Name column. The Gallery detail column is narrower after the 196 pt category rail, and the sample calls `Table::show` directly without a horizontal ScrollArea. The table component keeps at least the computed column width (`crates/ui/src/components/table/ui.rs:69-75`), so the right-side columns can be clipped outside the parent viewport. Code-derived narrow-width risk; runtime rendering was not checked.

### P2 — Component Gallery developer samples stay split into narrow columns

`crates/app/src/component_gallery/component_gallery_surfaces.rs:303-390,452-490` uses fixed two-column layouts for DiffViewer/DatabaseTreeNode and ExplainPlanTree/LogViewer samples, regardless of detail-pane width. With the Gallery's 196 pt category rail, each sample can become narrow at the supported minimum window; the depth-4 tree labels also spend horizontal space on indentation, and DatabaseTreeNode paints labels/details without truncation (`crates/ui/src/components/tree/ui.rs:90-132`). Long identifiers and detail text can be clipped in the tree sample. No single-column fallback exists. Code-derived narrow-width risk; runtime rendering was not checked.

### P2 — Component Gallery Connection Health cards cannot adapt to narrow columns

`crates/app/src/component_gallery/component_gallery_surfaces.rs:587-652` places the connection card and health-monitor samples in two fixed columns. Each health sample is a single non-wrapping row: `crates/ui/src/components/workspace/ui.rs:299-339` paints the full connection name, driver tag, and optional latency as ordinary labels, without truncation, wrapping, or a compact layout. Because the Gallery detail pane shares the window with its 196 pt category rail, these cards can become cramped and their trailing driver/latency text can extend beyond the visible column at narrow widths. Code-derived layout risk; runtime rendering was not checked.

Component Gallery Database Shell specimens (`crates/app/src/component_gallery/component_gallery_surfaces.rs:557-679`) were checked: driver badges wrap, ConnectionCard reserves its status width and truncates its identity fields, and StatusBar limits left-side items around right-side controls with an overflow indicator. The additional narrow-column risk is specific to Connection Health cards above. Runtime visual verification was not performed.

### P2 — Component Gallery Agent samples use fixed narrow columns and an unwrapped safety row

`crates/app/src/component_gallery/component_gallery_agent.rs:186-190,231-236` always splits reasoning/plan and tool/approval demonstrations into two columns, with no single-column fallback. The approval specimen includes a long impact line and SQL statement (`:268-278`); the plan renders long task titles and completion details on one horizontal row (`crates/ui/src/components/agent_primitives/disclosure_ui.rs:156-220`). In the reduced Gallery detail pane, these samples can become cramped or clip their trailing content. The same category places the “Destructive Action Protection” label and a long DROP TABLE trigger button in a non-wrapping row (`component_gallery_agent.rs:315-333`), which can exceed the available width. Code-derived layout risk; runtime rendering was not checked.

Agent composer/context/status/action chips wrap or size to available width (`component_gallery_agent.rs:81-185`); no additional defect was established for those samples from this source review. Runtime interaction and visual states were not checked.

### P2 — Component Gallery Rendering samples exceed the available detail width

`crates/app/src/component_gallery/component_gallery_rendering.rs:86-130` lays out each stroke specimen in a single horizontal row using fixed widths totaling 496 pt before egui item spacing (46 + 168 + 54 + 54 + 54 + 120). `:142-174` similarly allocates four fixed 220 pt text columns plus the 36 pt row label, exceeding 900 pt before spacing. Unlike the alpha-blending section (`:69-83`), neither section is inside a horizontal ScrollArea or uses responsive columns. The Gallery detail pane is narrower than these rows at supported window widths, so the stroke examples and later text columns can be painted outside the visible content. Code-derived layout defect; runtime rendering was not checked.

Rendering overlay specimens (`component_gallery_rendering.rs:187-266`) use three fixed 180 pt surfaces in one row; at the Gallery detail width, the third sample can also be clipped. The modal specimen caps its backing surface at 620 pt and centers a 260 pt modal within it, so that source does not establish a separate modal-width issue. Runtime visual verification was not performed.

Explorer database/schema list rechecked at `crates/app/src/explorer/explorer_schema_tree_view.rs:51-120`, `explorer_schema_node_view.rs:32-79`, and folder state keys in `explorer_table_folder_view.rs:28-35` plus `explorer_schema_object_folders_view.rs:105,149,192`: database/schema nodes include connection identity in their persistent IDs, but child category folders key only on folder kind and schema name. Switching connections with identically named schemas can therefore carry the expanded folder state across; this is the existing P2 above. Rows still use the shared ellipsis painter without full-value hover, also covered by the Explorer truncation finding. No separate geometry defect was established from source; runtime rendering was not checked.

### P2 — Explorer Table Details reuses folder expansion state by table name

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, `TableDetailsView::draw` receives the selected table name and `UiTableInfo` only (`crates/app/src/explorer/explorer_schema_objects_view.rs:165-168`). Its Columns, Foreign keys, and Indexes folder IDs include only the folder kind and table name (`crates/app/src/explorer/explorer_table_details_view.rs:25-27,73-76,114-117`). Selecting same-named tables from different schemas or connections therefore reuses their open/closed states; a folder opened for one table may unexpectedly appear open for another. Code-derived UI state-scoping defect; runtime rendering was not checked.

### P2 — Table Structure primary-key badge can exceed the card width

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, the metrics row joins every primary-key column name into one badge (`crates/app/src/table/table_structure_surface_view.rs:74-88`). The shared `Badge` lays that text out without wrapping and allocates the resulting full text width (`crates/ui/src/components/badge/ui.rs:79-88`); `horizontal_wrapped` can move the badge as a whole but cannot reduce its intrinsic width. A table with a large composite key can therefore push this badge beyond the Structure card. Code-derived layout risk; runtime rendering was not checked.

### P2 — Table Relations opens a referenced table without its schema

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, the Relations action carries only `relation.to_table` (`crates/app/src/table/table_relations_surface_view.rs:152-162`), and its handler calls `open_table(table)` (`crates/app/src/table/table_relations_view.rs:16-20`). That helper delegates with `schema: None`, although `UiTableForeignKey` contains `to_schema` (`crates/protocol/src/runtime_schema_types.rs:215-225`) and the app has a schema-aware navigation path (`crates/app/src/workspace/workspace_actions.rs:92-98`). Following a foreign key into another schema can therefore open the same-named table in the current schema instead of the referenced target. Code-derived navigation defect; runtime behavior was not checked.

### P2 — Table Constraints displays a fabricated primary-key name as the database name

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, `primary_key_rows()` constructs `pk_<table>` for the primary-key row (`crates/app/src/table/table_metadata_surface_view.rs:223-235`), and the table presents this value under the “Constraint Name” column (`:47-51,307-309`). The source model contains only `primary_key: Option<Vec<String>>`, with no constraint-name field (`crates/protocol/src/runtime_schema_types.rs:83-94`), so the displayed identifier is synthesized rather than read from the database. Users can mistake this placeholder for the actual constraint name. Code-derived misleading-value UI defect; runtime rendering was not checked.

### P2 — Table Dependencies hides navigation for a same-named table in another schema

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, the Object Name cell displays a schema-qualified dependency (`crates/app/src/table/table_metadata_surface_view.rs:410-415`), but shows its Open Table button only when `dependency.name != info.name` (`:416-432`). `UiTableDependency` carries schema and name separately (`crates/protocol/src/runtime_schema_types.rs:118-125`), and navigation already accepts both (`table_metadata_view.rs:55-62`). If a dependency targets a table with the same name in a different schema, the row suppresses the button despite representing a distinct object. Code-derived navigation-affordance defect; runtime behavior was not checked.

### P2 — Table DDL editor stays editable while a submitted script is executing

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, `draw_ddl_script_card` passes the pending request state as `executing` (`crates/app/src/table/table_editor_view.rs:83-90`), but the editor's read-only setting depends only on `writable` (`crates/app/src/table/table_ddl_surface_view.rs:222-230`). The execute command snapshots the script into an owned SQL string before dispatch (`table_editor_view.rs:30-39,55-65`), and the editor header only hides Apply while execution is pending (`table_ddl_surface_view.rs:168-205`). Users can therefore change the visible script while a different submitted version is executing, without an in-editor pending indicator; the edits are not part of that request. Code-derived interaction/state-display defect; runtime behavior was not checked.

### P2 — New Connection SSH Browse button can exceed its reserved column width

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, `ssh_key_cell` reserves `browse_w = 68.0` and computes the input width from that assumption (`crates/app/src/connection/advanced_panels.rs:375-386`). The Browse control uses both an icon and localized text, including Vietnamese “Duyệt tìm” (`crates/app/src/connection/advanced_panels.rs:385-393`, `crates/ui/locales/vi.yml:108`); the shared Button derives its width from the icon-plus-label layout and button padding rather than the caller's 68 pt estimate (`crates/ui/src/components/button/ui/button.rs:258-270,428-451`, `crates/ui/src/components/button/handlers/size.rs:58-63`). The input, fixed 8 pt gap and intrinsic button are placed in one non-wrapping horizontal row inside the reserved key column. Thus the button's actual width can exceed the estimate and push the row past that column, narrowing or clipping the neighboring form layout. Code-derived layout risk; runtime rendering was not checked.

New Connection network credential rows were checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/connection/form_fields.rs:136-268`). Host/Port and Database/Username use integrated Input labels and the same top-aligned `form_row`; required/invalid messages are attached to their own field, so one error expands that cell without moving the adjacent control's top edge. No separate alignment or clipping defect was established for these rows from source; the mixed manual/integrated label gaps elsewhere and the SSH Browse width risk are recorded above. Runtime rendering was not checked.

New Connection Password/SSL row was checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/connection/form_fields.rs:263-309`). Password uses the shared labeled password control; SSL guidance is laid out to the cell width and wraps through egui's painter layout, and the segmented tabs allocate widths from their label measurements inside the half-width row. The source review did not establish a separate clipping defect for this row. The existing label/control gap mismatch and hardcoded English SSL option labels are listed above; runtime rendering was not checked.

### P2 — New Connection Production warning is crowded out by SQLite safety options

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, the Safety Policy cell places all contents in one `ui.horizontal` row (`crates/app/src/connection/form_fields.rs:109-139`). For SQLite in Production, that row contains both “Read-only mode” and “Create database file if it does not exist (SQLite)” checkboxes plus the Production warning (`crates/ui/locales/vi.yml:50-52`). The compact Checkbox sizes its label to the remaining parent width and can consume that remaining width (`crates/ui/src/components/selection/ui.rs:64-105`); the final warning is then rendered as a plain label with only whatever width remains. At the fixed New Connection dialog width, this combination can force the warning into a very narrow area, making the production-safety message hard to read. Code-derived layout risk; runtime rendering was not checked.

New Connection Cloud Presets & URI Importer was checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/connection/advanced_panels.rs:32-141`). The preset selector and Apply button fit a single row at the configured 820 pt dialog width; the auth warning is conditional on token mode, and the URI field/guidance use the panel width with Import on a separate row. No additional code-derived layout defect was established for this panel. Hardcoded preset/auth labels remain in the localization findings above; runtime rendering was not checked.


New Connection SQLite database-file path row and persistent Test diagnostics strip were rechecked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/connection/view.rs:298-351,452-510`). At the configured dialog width the file path receives the remaining width and Browse keeps its separate 110 pt allocation; no additional row-width defect was established. Diagnostics retain a fixed five-row area and truncate each stage message, which is the existing P2 finding above; no new diagnostics layout finding was added. Runtime rendering was not checked.

Query Editor initial-focus path was checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/query_workbench/query_documents.rs:186-201,375-389`, `query_editor_surface_view.rs:97-125`). Creating/duplicating a document activates the Query surface and sets the one-shot focus flag; rendering passes it to `SqlEditor` and clears it after the editor response. No separate initial-focus defect was established from source. The narrow right-dock viewport and popup-overlap risks remain recorded above; runtime focus was not checked.

### P2 — Query completion truncates identifier and schema details without full-value access

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, completion rows show the item label in a bounded column with `.truncate()` and the qualified detail in a second bounded column with `.truncate()` (`crates/app/src/query_workbench/query_completion_popup_view.rs:186-216`). The row click response has no hover tooltip or copy/detail action (`:219-226`). Unqualified schema completion can return same-named tables from different schemas, distinguished by the qualified `detail` (`crates/ui/src/query/schema_completion.rs:385-395`); long names/schema paths can therefore be cut off with no way to inspect the full identifier in the popup. The selected-item note does not guarantee recovery: table documentation contains only a column count (`schema_completion.rs:389-394`) and that note is truncated too (`query_completion_popup_view.rs:128-131`). Code-derived discoverability defect; runtime rendering was not checked.

### P2 — Query signature-help popup can exceed the height used to clamp it

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, `draw_signature_help` clamps popup position using a fixed 112 pt height (`crates/app/src/query_workbench/query_editor_support.rs:362-378`) but renders the full signature label, a wrapping row of every parameter, and documentation without a max-height or scroll region (`:379-407`). User-defined function signatures are built from all declared parameters (`crates/ui/src/query/intelligence.rs:434-480`), so a high-arity or long-parameter function can make the popup taller than the clamp calculation. Near the bottom edge, the rendered popup can extend beyond the visible content area. Code-derived layout risk; runtime rendering was not checked.

### P2 — Query rich-hover popup can exceed its height clamp

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, rich-hover placement assumes a 400 pt popup height (`crates/app/src/query_workbench/query_editor_support.rs:73-99`), but the `FloatingPopup` is not given a max height or scroll area (`:101-109`). Function hover renders every parameter in a wrapping row (`:262-296`), and the parameter list is copied from the database function signature (`crates/ui/src/query/intelligence.rs:308-325,434-457`). A high-arity function can therefore make the popup taller than the 400 pt position clamp; near the bottom of the content area, the remaining parameters can extend beyond the visible screen. Code-derived layout risk; runtime rendering was not checked.

### P2 — Insert Row form cannot enter multiline column values

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, every writable column, regardless of its database type, is edited with the shared `Input` (`crates/app/src/table/table_insert_row_surface_view.rs:265-288`). That component constructs `TextEdit::singleline` (`crates/ui/src/components/input/text.rs:186-195`), and the Insert Row form provides no multiline editor. Users therefore cannot enter values containing line breaks into TEXT/JSON or other multiline-capable columns through this form. Code-derived data-entry UI limitation; runtime text-input behavior was not checked.

### P2 — Insert Row quick-fill actions generate values for read-only columns

At reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f`, both Fill Required and Generate All iterate every column and write sample values without checking `ColumnWritePolicy` (`crates/app/src/table/table_insert_row_surface_view.rs:106-120`). The per-column editor hides its input and shows only a read-only reason for blocked columns (`:265-273`), so values generated into those fields are invisible. Submission then rejects any non-empty blocked column (`crates/app/src/table/table_editor_values.rs:37-44`). On tables with non-writable columns, either quick-fill action can therefore create an invisible value that makes submission fail, with no field the user can edit to fix it; Clear All is the only visible recovery. Code-derived UI interaction defect; runtime behavior was not checked.

Insert Row Submit/error state was checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`table_insert_row_surface_view.rs:39-55,291-299`). The destructive alert is inside the dialog's outer vertical body scroll, outside the nested column-list scroll, so it is not clipped by that inner list viewport. The per-field `NULL` warning matches the parser, which treats case-insensitive `NULL` as `UiCell::Null` before text-type handling (`table_insert_row_surface_view.rs:267-288`, `table_editor_values.rs:150-160`). No additional error-state UI defect was established in this check; runtime rendering was not checked.

Table Pending Changes and confirmation dialogs were checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/table/table_mutation_dialog_surface.rs:85-153,155-256,283-325`). The grouped change list scrolls vertically, row/cell actions sit in wrapping rows, and Apply/Delete confirmations keep their actions in short rows with wrapped descriptions. No additional code-derived clipping defect was established here; hardcoded English action labels remain part of the Table UI localization inventory above. Runtime rendering was not checked.


Value Inspector truncated-value actions were rechecked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/result_grid/result_grid_edit.rs:143-168,201-219`, `result_grid_inspector_surface_view.rs:221-241`). Opening a truncated cell clears the editable-cell state, so `writable` is false and the footer omits Apply; truncated byte export is also disabled. The silent JSON-tree cutoff and duplicate Hex/Base64 warning remain the existing findings above. No additional truncated-value action defect was established; runtime interaction was not checked.

Settings Diagnostics was checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/settings/settings_diagnostics_view.rs:18-111`). The summary uses wrapping labels, recent-error rendering is capped at five rows, the two actions share a single row, and the redaction note follows separately. The summary builder currently contributes at most the current runtime error (`crates/app/src/shell/sidebar/problems_view.rs:220-226`), so the five-row cap does not establish a hidden-history issue for this panel. No additional code-derived layout defect was found; English headings/actions remain part of the Settings localization finding above. Runtime rendering was not checked.

Settings Security preferences were checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/settings/settings_system_view.rs:104-121`, `crates/ui/src/components/selection/ui.rs:61-90`). The two security checkboxes are rendered vertically; the shared Checkbox component computes text width from parent availability and lays out wrapping text, so the long redaction label does not establish a source-derived horizontal overflow defect. Labels are English, covered by the existing Settings localization finding. No additional geometry finding; runtime rendering was not checked.

Explorer initial sidebar state was checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/workspace/tests/workspace_shell_tests.rs:5-16`, `crates/app/src/explorer/explorer_surface_view.rs:33-51,119-164,185-199`, `crates/app/src/explorer/explorer_toolbar_view.rs:143-176`). Default workspace opens Explorer with Welcome selected; a pending empty catalog renders Loading, a failed load renders Retry/New connection actions, and a loaded empty catalog renders localized guidance plus New Connection. No additional code-derived defect was established in the initial empty state; existing error/loading-row crowding risks are listed above. Runtime state rendering was not checked.

Main shell topbar was rechecked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/shell/chrome/shell_topbar_view.rs:133-161,206-235,278-292,451-507`; minimum app width `crates/native-app/src/main.rs:453`). The connection name is capped and exposes its full value on hover, global actions are right-aligned, and Quick Open applies a bounded width. No additional supported-width crowding defect was established in the initial state. The existing incorrect driver badge for non-SQLite/non-PostgreSQL drivers and English action labels remain recorded above; runtime rendering was not checked.

Workspace tab strip in the fresh Welcome state was checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/workspace/workspace_tabs_surface_view.rs:75-143,151-199`). It shows the Welcome tab and New Query action in a horizontal scroll area; at the supported minimum window width the first-entry pair does not establish a crowding or clipped-action defect. The existing finding about New Query moving offscreen applies after the tab strip grows and remains listed above; runtime rendering was not checked.

Status bar in the fresh disconnected state was rechecked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/shell/chrome/shell_chrome_view.rs:147-181`, `shell_statusbar_view.rs:33-65,72-123,143-169`, `connection/connection_status.rs:177-208`). It explicitly shows Not connected, omits a connection name/database/schema unless a connection is present, and keeps the output-panel action in the right group. The default PostgreSQL driver label is still shown as the default dialect beside the explicit disconnected status; this does not by itself establish a misleading Connected state. No additional initial-state UI defect was established. The existing long-schema statusbar crowding finding remains above; runtime rendering was not checked.

Left activity rail was checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/shell/activity_bar_view.rs:20-48,50-103,132-148`; default state `crates/app/src/workspace/tests/workspace_shell_tests.rs:5-16`). Explorer is the initial selected activity, selected controls receive an accent treatment, and Settings stays at the bottom with space reserved; no additional geometry/selection defect was established. English tooltips and accessible names remain the existing localization finding; runtime hover/focus rendering was not checked.

New Connection basic form field alignment was rechecked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/connection/form_fields.rs:38-136,145-287`, `connection/layout.rs:1-37`, `crates/ui/src/components/input/text.rs:127-163`, `input/password.rs:89-116`). Each row computes proportional cell widths after subtracting the gap; text and password inputs share the same label stack, width resolver and frame-width inset. The dialog clamps its requested 820 pt width to viewport width minus margins (`crates/app/src/connection/view.rs:153-166`, `crates/ui/src/components/common/layout.rs:18-40`). Source does not establish a misaligned input edge in these rows, so no new alignment bug was logged; visual perception remains unverified by design.

New Connection validation state was checked at reviewed SHA `cdc8afa67cd02ae700493b39c30f18fd112f332f` (`crates/app/src/connection/form_fields.rs:145-268`, `crates/ui/src/components/input/text.rs:127-143,250-278`, `crates/app/src/connection/view.rs:153-177`). Field-specific errors appear below their own controls; the form rows keep their top alignment and the modal body is scrollable, so one invalid field increases that row's height without moving its neighbor's control horizontally or clipping later fields from the body. No additional validation-state layout defect was established; the 2 pt label/control gap mismatch is already recorded above. Runtime validation rendering was not checked.
