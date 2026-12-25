# Query Editor and Data Grid cleanup — Plan

State: REVIEW
Branch: `claude/project-thread-h20x65`

## Goal

Split the oversized functions in `query_workbench` before rebuilding the UI to the Stitch design, without changing behavior.

## Scope

| Function | Before | After |
|---|---|---|
| `handle_table_preview_key` | 148 lines, ~49 branches | `table_data_preview_keys.rs`, split by shortcuts, edit mode and movement |
| `render_record_view` | 331 lines | `table_data_record_view.rs`, split by navigation, field and editor kind |
| `render_result_toolbar` | 154 lines | Summary and one function per button |
| `render_query_tabs` | 179 lines | Context menu, trailing buttons and rename form |
| `render_overflow_toolbar` | 110 lines | `overflow_actions` list |
| `on_execution_event` | 118 lines | Message logging, event handling and queries waiting on a transaction |
| `ShortcutChord::matches_keystroke` | ~18 branches | `is_zoom_in` extracted |

CI was already failing on `main`, so its repairs are included as separate commits.

## Out of scope

- `activity_rail.rs`, `islands_shell.rs`, `status_bar.rs`: rewritten on the app shell branch.
- `islands_welcome_center.rs`, `workspace_tabs_view.rs`: only carry commit `cda44f6` from PR #664, because `cc-scan` fails on `main` without it.
- Runtime, protocol and database behavior.

## Provider

PostgreSQL and SQLite: no impact, UI layer only.
