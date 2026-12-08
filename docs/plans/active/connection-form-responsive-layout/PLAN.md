# Connection Form Responsive Layout

State: RUNTIME_VERIFY.

## Goal

Use the shared `FormGrid` for New/Edit Connection fields so related inputs
switch from multiple columns to one column when the dialog's local content
width is too small.

## Evidence

At baseline `335abe9d8fdf329b829d272ddcaea25016ab4234`, the general and server
credential rows in `crates/app/src/connection/form_fields.rs` use weighted
fixed-width `form_row` layouts. The SQLite database path and Browse action also
use a fixed horizontal row. The shared `FormGrid` is available from
`crates/ui/src/components/form/grid.rs`.

The dialog's requested 820-point width and 460-point body height are already
clamped to the viewport by `calculate_dialog_layout` in
`crates/ui/src/components/common/layout.rs`; this slice keeps those sizing
semantics and makes the form content adapt inside the resulting local width.

## Design contract

- Screen job: configure a database connection safely and quickly in a dense
  desktop IDE.
- Primary actions: Test and Save remain pinned in the dialog footer.
- Layout: keep aligned fields when each cell meets the 240-point minimum; use
  full-width stacked fields below that threshold. Keep SQLite's Browse action
  reachable when its path field is narrow, and stack Cloud preset's Apply action
  beneath the selector at compact widths.
- Visual system: keep existing DB Pro components, semantic theme tokens,
  spacing scale, section hierarchy, field labels and validation states. No new
  colors, cards, or decorative chrome.
- Keep connection semantics unchanged.

## Scope

- General profile and server credential rows.
- SQLite database file path and Browse action.
- Cloud preset selector and Apply action, SSL certificate fields, SSH tunnel fields.
- Focused layout coverage, native runtime captures and evidence.

## Non-goals

- Dialog animation, provider behavior, connection validation, credentials, or
  persistence.
- Global dialog dimensions: the shared dialog component already clamps its
  requested bounds to the screen.

## Acceptance

- Connection field rows use `FormGrid` and collapse to one column by local
  width.
- No connection field or SQLite Browse action extends beyond its parent at
  compact width; Cloud preset Apply remains reachable.
- Existing focus, error, required-field, secret, and draft behavior is intact.
- Focused tests, checks, and available light/dark runtime screenshots are
  recorded. Exact viewport gates unavailable on this host remain open.

## Current gate

The compact New Connection fields and SQLite Browse action are visible in
480×800 light/dark captures; standard 1280×800 normal, loading and error states
were inspected in both themes. Advanced SSL/SSH rows now use the responsive
grid, but a capture of those scrolled panels has not yet been collected. Taller
captures are host-capped at 838 logical points, and the 1440 light capture did
not arrive. Keep this plan in `RUNTIME_VERIFY` until advanced-panel and exact
viewport evidence is captured.

## Provider impact

PostgreSQL and SQLite: layout only; connection request and validation behavior
does not change.
