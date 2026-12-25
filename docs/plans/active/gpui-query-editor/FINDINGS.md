# GPUI query editor findings

## P0
None.

## P1
None known.

## P2
- The row limit applies to a single statement only. A script loads every row and pages them on the
  client. Inherited from `e7b6408`.
- Production connections are write-locked and the app has no control to unlock them. Inherited.
- The sort order of a result is lost when more rows are fetched from the server.
- Statements that share one editor row show one set of controls, for the first of them.
- The status bar shows server time and the toolbar shows elapsed time, so the two differ on a failed run.

## Fixed during verification
- Esc did not stop a run started with the mouse, because the clicked button had taken the focus.
- A cancelled script was logged as a failure of its first statement.
- The retry after a PostgreSQL catalog race stopped matching once errors carried a SQLSTATE.
- Statements of a read-only script all reported 0 ms.
- Run Current and Explain refused to run with the cursor in a statement's heading comment.
- A wide result pushed the pager and the record drawer off screen.
