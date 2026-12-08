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

## Advanced-panel follow-up

At baseline, cloud preset controls, SSL client-certificate inputs and SSH
connection fields also used fixed-width layouts. They now use local-width
`FormGrid` cells; the compact Cloud preset places Apply below its selector.
Geometry coverage exercises the four-cell SSH row. Runtime screenshots of the
advanced panels remain pending because the current capture fixture only captures
the dialog's initial scroll position.

## Disposition

At implementation SHA `4f4c2afef56ff5d6556ed083aba1fd0b311afce0`, the core
form rows use `FormGrid` cells sized from their local parent; the SQLite Browse
action moves below its path field at compact width. This follow-up applies the
same local-width behavior to SSL/SSH rows and stacks Cloud preset Apply when
compact. Focused geometry tests pass. Advanced-panel screenshots and exact-size
viewport captures remain open runtime gates.
