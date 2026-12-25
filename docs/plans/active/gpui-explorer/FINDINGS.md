# GPUI database explorer findings

## P0
None.

## P1
None known.

## P2
- Production connections refuse every write until they are unlocked, and the GPUI app has no unlock
  control. Drop and truncate therefore always fail there, with the reason shown in the dialog. The
  guard and the missing control predate this change.
- Export Data exports the loaded page only, because the protocol has no full-table export. A toast says
  how many rows are included.
- A schema cached before this change shows no sequences until it is refreshed.
- PostgreSQL indexes behind a unique constraint are offered for dropping; the server refuses and its
  message is shown.
- Exported schema DDL leaves out custom types, extensions, comments and grants, and says so.

## Fixed during verification
- After a drop, the cursor moved to the next object, so a second Delete aimed at it.
- An old server error stayed in the dialog after CASCADE was switched on.
