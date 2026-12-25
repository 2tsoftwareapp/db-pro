# GPUI app shell findings

## P0
None.

## P1
None known.

## P2
- At 140% zoom and above on a 1280px window, the right end of the status bar (notification bell) and,
  at 150%, the Ask AI button are clipped.
- The app menu labels show macOS shortcuts (`⌘,` and `⌘;`) on Linux. Inherited from `379a7c6`.
- At 1024px width the environment badge in the query toolbar is clipped. Belongs to the query screen.

## Fixed during verification
- Popovers opened from the status bar inherited its monospace font.
- Long feedback text in the status bar lost its beginning instead of its end.
- The connection chip slid under the search box in narrow or zoomed windows.
