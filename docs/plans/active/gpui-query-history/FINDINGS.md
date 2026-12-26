# GPUI query history findings

## P0
None.

## P1
None known.

## P2
- Agent statements recorded before this version have no source, so they stay in the list.
- Only the latest 500 entries are loaded and searched. The count says so.
- The row count is the number of rows returned, so the row limit caps it.
- PostgreSQL constraint and permission errors have no SQLSTATE. Inherited.
- The monitoring advisor's latest SELECT now ignores agent statements, because it reads the same list.
- After a cancel the editor can show "running" for up to 2 s while the database answers.

## Fixed during verification
- The first open selected the oldest entry when queries had run before the tab existed.
