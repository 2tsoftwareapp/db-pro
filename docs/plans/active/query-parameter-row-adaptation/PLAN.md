# Query Parameter Row Adaptation

State: RUNTIME_VERIFY.

## Evidence

The layout audit identifies Query Workbench parameter rows as a non-wrapping
sequence of placeholder, value input and secret checkbox (§4.5). At source
baseline `c564816b4d333ecf2a045d3399bd72132d5401a9`, `draw_parameter_row` uses
`ui.horizontal` and a fixed 180-point input in
`crates/app/src/query_workbench/query_parameters_view.rs`.

## Goal

Keep every query parameter control reachable within a narrow output/editor panel.

## Scope

- Stack parameter label, value input and secret checkbox in compact parents while
  retaining the existing inline row at medium and wide widths.
- Preserve 180-point input width when it fits and retain all existing value and
  secret state semantics.
- Reserve bounded editor height for the optional panel and scroll excess rows so
  the controls remain visible above the status bar.
- Add a narrow-parent layout regression test and inspect native runtime captures.
- Add a deterministic `DB_PRO_CAPTURE_QUERY_PARAMETERS` fixture for those captures.

## Non-goals

- Redesign parameter metadata or add nullable/default controls.
- Change parameter parsing, binding, persistence or provider support.
- Migrate other query workbench toolbars, tabs or popovers.

## Acceptance

- Parameter row content stays within the parent width at compact sizes.
- Opening the panel still does not persist an empty parameter value.
- Focused tests and UI quality gates pass; runtime evidence is documented.
- Exact viewport sizes unavailable on the host remain an open gate.

## Current gate

Runtime evidence confirms the parameter panel and controls remain visible above
the status bar at logical 1280×800 in light and dark themes. The host capture
driver caps taller windows at 838 logical points, so the requested 1440×900 and
1920×1080 exact-size captures are still pending. See `VERIFICATION.md`.

## Provider impact

PostgreSQL: no behavior change. SQLite: no behavior change. This is layout-only.
