# GPUI data grid

State: REVIEW
Branch: `claude/project-thread-nqj3n5`

## Goal
Screen 4 of 22 in the Stitch migration (project 12872578328774344113, screens 08, 26, 27, 28, 29 and 31):
filter, sort, inspect and edit the rows of a table, and see exactly what will be written before it is.

## Baseline (`cb8c253`)
Filters were built one column at a time in a form. Save wrote staged edits without showing them, a row
changed by someone else produced a plain error, closing a tab dropped staged edits silently, and
PostgreSQL enum cells could not be saved.

## Scope
1. WHERE and ORDER BY boxes (`row_filter*.rs`, `table_data_filter*.rs`) with suggestions for columns,
   operators, enum values and keywords. Core turns the parsed condition into bound parameters
   (`sql_builder/condition.rs`).
2. Grid (`table_data_table.rs`, `table_data_cells.rs`): typed headers, key and link icons, enum and boolean
   pills, a State column while changes are staged, and a context menu.
3. Columns list (`table_columns.rs`), pager with total and row limit (`table_pages.rs`, `table_data_footer.rs`).
4. Inspector (`table_inspector_view.rs`, `table_links.rs`): cell, row fields, staged changes, and foreign key
   links in both directions that open the related rows.
5. Review panel (`table_data_edit/review.rs`): each staged change, a revert for each, and the statements that
   will run, produced by the same builder that runs them.
6. Conflicts (`table_data_edit/conflict.rs`): value at load, value in the database and pending value side by
   side, then keep the database value or stage the pending one again.
7. Discard confirmation (`table_discard_dialog.rs`) for Revert, closing a tab and reloading over staged edits.

## Decisions
- The WHERE box accepts comparisons, `LIKE`, `IN`, `BETWEEN`, `IS NULL`, `AND`, `OR`, `NOT` and
  parentheses. It is parsed, never pasted into SQL. Anything else is refused, with "Open in Query".
- Rows are always ordered by the primary key last, so a saved row does not move to another page.
- A batch is one transaction. A conflict rolls it all back and everything stays staged.
- NULL in a typed column is written as the keyword, because PostgreSQL refuses a text NULL for a numeric column.
- Tables without a primary key, and read-only connections, can be read but not edited.

## Non-goals
Bulk edit and AI Fill (screen 5), table properties (screen 6), DDL viewer (screen 7), export dialog (screen 9).

## Provider matrix

| Provider | Filter and sort | Edit, insert, delete | Conflict check | Enum values |
|---|---|---|---|---|
| PostgreSQL | run | run | run | run |
| SQLite | run | run | run | no enum type |
| MySQL, SQL Server, Oracle | implemented, not run | not run | not run | not run |
