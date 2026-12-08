# Findings

## P2 — Core connection fields keep fixed two-column widths in compact dialogs

- **Evidence:** At baseline `335abe9d8fdf329b829d272ddcaea25016ab4234`,
  `form_fields.rs` calculates weighted row widths and renders fixed horizontal
  cells; the SQLite path row keeps a minimum 120-point input beside a 110-point
  Browse button.
- **Failure scenario:** When the shared dialog clamps itself to a narrow
  viewport, fixed columns and controls can become too small or exceed the local
  available width.
- **Scope:** Migrate core profile/server fields to `FormGrid`; place SQLite
  Browse below the path input when the local width is compact.
- **Coverage:** Add geometry/state-preservation regressions and native captures.
- **Provider impact:** None for PostgreSQL or SQLite; only presentation changes.

## Corrected audit premise

The audit calls out the dialog's fixed requested dimensions. At the source
baseline above, the shared `calculate_dialog_layout` clamps width and body height
to viewport bounds. This slice does not change that already-responsive behavior.

## Open follow-up

Advanced cloud, certificate, SSH and tags subpanel rows still use fixed layouts
at this baseline and are outside this focused slice.

## Disposition

At implementation SHA `cdc61721807441aff400ccadeca2aa9f89f4ca9f`, the core form
rows use `FormGrid` cells sized from their local parent; the SQLite Browse
action moves below its path field at compact width. Unit geometry
tests pass and the compact captures show the fields/action within the dialog.
The advanced subpanel follow-up and exact-size runtime captures remain open.
