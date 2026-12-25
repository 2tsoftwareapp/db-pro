# GPUI bulk edit and AI Fill findings

## P0
None.

## P1
None known.

## P2
- Each row is its own statement, so a batch near the 1000 row limit is slower than a multi-row INSERT.
- Sorting or reloading while the update panel is open clears the ticks. The panel still names its rows and
  changes exactly those.
- Bulk actions cover loaded rows only, not every row that matches the filter.
- A staged delete matches the row by primary key only. Inherited from the data grid.
- The Delete key acts on the ticked rows even when the cell cursor is on another row. The rows are marked and
  nothing is deleted before the review.

## Fixed during verification
- Escape and the save shortcut did nothing after a panel opened, because nothing had the focus.
- A problem with the form was shown under the grid instead of in the panel, and suggested an action the form
  does not have.
- Searching the loaded rows dropped the ticks, but the grid went on showing them.
- "Filter Value" on NaN or Infinity (PostgreSQL), or on text in a number column (SQLite), wrote a condition that the
  WHERE box refused. Left open by the data grid screen.
- Hints in empty fields repeated the data type and looked like values.
- AI Fill asked for a value of SQLite's `INTEGER PRIMARY KEY`, which the database numbers itself.
