# Findings

## P2 — Query parameter controls can overflow their panel

- **Evidence:** At baseline `c564816b4d333ecf2a045d3399bd72132d5401a9`, `draw_parameter_row` lays out the label,
  fixed 180-point input and secret checkbox in one `ui.horizontal` row.
- **Failure scenario:** A compact editor/output panel is narrower than the row's
  combined minimum, so trailing controls can be clipped or drawn outside the
  useful panel area.
- **Scope:** Let the existing controls wrap inside their current parent.
- **Coverage:** Existing empty-value state test plus a narrow-parent geometry test.
- **Provider impact:** None for PostgreSQL or SQLite; only presentation changes.

## P2 — The parameter panel can be clipped below the status bar

- **Evidence:** Native capture on the unmodified layout showed only the
  “Parameters · 1” heading at the bottom edge; the label, input and secret
  checkbox were below the visible work area. The editor layout reserved the full
  available height before drawing optional panels.
- **Failure scenario:** Opening the parameter panel does not expose a usable
  value input in the standard 1280×800 window.
- **Scope:** Reserve panel height from the editor split and cap/scroll the panel.
- **Coverage:** Layout geometry tests and deterministic native capture fixture.
- **Provider impact:** None for PostgreSQL or SQLite.

## Disposition

Both findings are addressed in source and focused layout tests. The native
capture fixture confirms the parameter controls are visible at 1280×800 in both
themes. Exact 1440×900 and 1920×1080 acceptance captures remain pending due to
the host's 838-point logical-height cap; keep the plan in `RUNTIME_VERIFY`.
