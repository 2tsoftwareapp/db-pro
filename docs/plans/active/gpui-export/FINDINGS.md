# GPUI export findings

## P0
None.

## P1
None known.

## P2
- SQLite has one connection, so other queries on it wait until a complete export ends or is stopped.
- An Excel file is built in memory and holds at most 1,048,575 rows. Larger exports are refused.
- MySQL, SQL Server and Oracle load a complete export into memory before writing it, within the query timeout.
- A complete export runs the query again, so it can differ from the rows on screen.
- Cells over 64 KB are shortened on screen. Selected and loaded exports are refused for them and point to the
  complete export.
- Staged changes are left out, and the panel says so. Hidden columns are included.
- Exports are not recorded in the query history.
- Inherited, not fixed: `query_page` is not forwarded by the connector wrappers. With a limit of 200,
  PostgreSQL returned 100,000 rows before the result was cut.

## Fixed during verification
- Export Data in the Explorer did not open the panel until the grid had loaded.
- The panel covered part of the editor toolbar.
- The background of selected rows was patchy.
- The message after stopping covered the panel's buttons.
- A write error began with an internal prefix.

## Fixed after review and CI
- A complete table export did not check for an open transaction, so it could leave out uncommitted changes.
- On SQLite a stopped export could be reported just before its unfinished file was removed.

## Fixed from the reviewer's post-merge notes
- "Selected rows" did not export ticked row checkboxes from the bulk-edit screen, only cells with
  a selected cell.
- Opening Export while the add/bulk-edit/AI Fill row panel was open stacked both panels beside the
  grid.
