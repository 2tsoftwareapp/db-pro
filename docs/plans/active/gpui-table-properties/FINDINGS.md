# GPUI table properties findings

## P0
None.

## P1
None known.

## P2
- The connection's query timeout (30 s by default) also limits design changes, so a long concurrent index
  build can time out and leave an invalid index. Such an index is shown as invalid and can be dropped.
- Column-level grants are not shown; only table-level privileges are.
- Production connections refuse every write, and the GPUI app has no unlock control. This predates the
  change.
- SQLite does not report table or index sizes here.
- `app::i18n::tests::applying_locale_translates_gpui_keys` failed once and then passed in more than 40
  repeated runs. It changes a process-wide locale and this branch does not touch that code. Cause not
  confirmed.

## Fixed during verification
- Escape in the Properties tab reached the hidden grid and closed the table.
- One column of a composite unique key was labelled "UNIQUE" as if it were unique by itself.
- A new foreign key without target columns showed an empty "()" after the table name.
- SQLite listed two empty permission tables under the note that it has no privileges.

## Fixed after review
- A non-ASCII column name after `UPDATE OF` in a trigger's events panicked the planner.
- Repeated spaces in trigger events were refused.
- Altering a policy did not check that its expressions fit its command, so only the server refused it.
