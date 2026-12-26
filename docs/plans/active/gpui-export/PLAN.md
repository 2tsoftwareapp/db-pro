# GPUI export

State: REVIEW
Branch: `claude/project-thread-6m9gyw`

## Goal
Screen 9 of 22 in the Stitch migration: choose which rows to export, see how the file will look, follow the
export while it runs, and stop it.

## Baseline (`8058649`)
A menu exported the rows already loaded, with no choice of rows or options. Export Data in the Explorer
opened the table and exported only its loaded page, so a large table was cut off without a warning.

## Scope
1. Panel (`export_panel*.rs`): source, scope, format and options, destination, a preview of the first lines,
   and a footer for progress, stop, the replace question, the result and errors.
2. Scopes (`export_rows.rs`): selected, matching the search, loaded, and complete.
3. Row selection (`row_selection.rs`) in query results and table data: click a row number while the panel is
   open, Shift for a range, Ctrl or Cmd for one row.
4. Writer (`core/application/result_writer.rs`): one row at a time, shared by the preview, rows in memory and
   complete exports.
5. File (`core/application/export_file.rs`): written beside the destination and moved into place when finished.
6. Complete export (`core/application/export_stream.rs`, `DbConnector::stream_query`): reads the query or table
   again without the row limit and writes rows as they arrive.
7. Explorer Export Data opens the panel with the complete table chosen.

## Decisions
- The design shows "Complete result" disabled. It is enabled here, because it is what makes the Explorer
  export correct. It stays disabled, with the reason, for scripts with several statements and for statements
  that are not a single read.
- PostgreSQL reads on its own connection in a `READ ONLY` transaction, so the editor stays usable and a
  function in the query cannot write. Stopping cancels that backend only.
- Temporary tables and uncommitted changes are not visible to that connection, so a complete export is
  refused while a transaction is open.
- Text that a spreadsheet would run as a formula is escaped by default. The option can be turned off.
- PostgreSQL COPY is offered only for PostgreSQL connections.
- One export at a time per connection. Closing the panel does not stop it; the status bar shows it.

## Non-goals
Database backup, import, scheduled exports, and an entry in the query history.

## Provider matrix

| Provider | Selected, matching, loaded | Complete |
|---|---|---|
| PostgreSQL | run | run, streamed |
| SQLite | run | run, streamed |
| MySQL, SQL Server, Oracle | same code, not run | buffered in memory under the query timeout, not run |
| MongoDB | uses its own document view, not part of this screen | same |
