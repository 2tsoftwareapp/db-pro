# GPUI bulk edit and AI Fill

State: REVIEW
Branch: `claude/project-thread-0izxv6`, from `main` after the data grid (#671)

## Goal
Screen 5 of 22 in the Stitch migration (project 12872578328774344113, screen 09): add, change and delete several
rows of a table at once, and let the configured AI provider suggest values.

## Baseline (`b6b73f0`)
Rows were added one at a time in a strip below the grid, cells were changed one by one or by pasting, and only the
focused row could be marked for deletion. No AI feature touched table data.

## Scope
1. Row checkboxes with a header checkbox (`table_data_table.rs`, `GridSelection::checked`). Bulk actions use the
   ticked rows, or the rows of the selected cells when none is ticked.
2. Toolbar: Insert One, Bulk Insert, Update One / Bulk Update (N), Delete One / Bulk Delete (N).
3. A panel beside the grid (`table_row_panel*.rs`, `table_data_edit/{panel,row_form,batch,bulk}.rs`) with three uses:
   one new row; many new rows as a JSON array; the same values for all chosen rows.
4. Deleting more than one row takes typing `DELETE N`. The question names the tables whose foreign keys point here.
5. AI Fill (`table_fill.rs`, `runtime/src/agent/table_fill.rs`): one field, every empty field of a new row, or 5 to
   50 generated rows.

## Decisions
- The design runs statements straight from the panel ("Confirm & Run"). Here the panel only stages, and the review
  opens with the exact SQL. There is one path to the database, with one transaction and one conflict check.
- In an update every column starts as "Keep". Only columns that were set are written.
- Rows being updated are remembered by primary key, so sorting the page while the panel is open cannot redirect
  the change. Staging is all or nothing.
- JSON rows are checked while typing. Numbers keep every digit. Unknown, computed and missing columns are refused
  with the row number. The limit is 1000 rows; larger loads belong in the import.
- Nothing is sent to the AI provider before the person accepts, once per session, a note that says what is sent:
  the table structure and what was typed. Up to 5 loaded rows are added only when a checkbox is ticked.
- Suggestions only fill the form. They are checked like typed values, and never replace a field that was edited
  while the request was running. A request can be stopped.
- "AI Fill All" leaves columns with a default alone, and is not offered for updates.

## Not taken from the design
- The audit log note: the app has no store for such an entry.
- Counts of dependent rows in the delete question: they would need an extra query for each foreign key.

## Non-goals
Updating or deleting rows that are not loaded (by condition), CSV import (screen 9), a new AI provider setting.

## Provider matrix

| Provider | Bulk insert, update, delete | AI Fill |
|---|---|---|
| PostgreSQL | run | run against a local stand-in |
| SQLite | run | run against a local stand-in |
| MySQL, SQL Server, Oracle | not run | not run |
