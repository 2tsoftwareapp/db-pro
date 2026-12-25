# GPUI data grid findings

## P0
None.

## P1
None known.

## P2
- A staged delete matches the row by primary key only. If someone changed the row after it was loaded, the
  delete still goes through; only a row that is already gone is reported as a conflict. Inherited.
- Functions, subqueries and comparisons between two columns are not accepted in the WHERE box.
- The first click on a column header sorts descending, which is the component's own order.
- At 1280 px wide with the Inspector open, the footer wraps to two lines.
- Saving returns to the top of the page and clears the selection.

## Fixed during verification
- Saving or inserting a PostgreSQL enum value failed with "operator does not exist: order_status = text".
- Inserting NULL into a numeric column failed because it was sent as text.
- An edited row moved to another place in the grid, because rows had no fixed order.
- The right-click menu never opened on a selectable cell.
- Shortcuts stopped working after a panel that held the focus closed.
- Whole numbers above 32 bits could not be entered in a SQLite INTEGER column.
- "Editing" stayed in the status bar after an edit was refused.
