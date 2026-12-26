# Schema Compare (screen 14) — Findings

Record only evidence-backed findings.

## P0

None.

## P1

None.

## P2

- The comparison scope model diffs snapshot vs. live schema of the *same*
  connection, not two independently selected connections as shown in the
  Stitch mockup. Flagged as a non-goal in PLAN.md; acceptable because it
  reuses the existing, already-working snapshot architecture rather than
  requiring a new two-connection picker for one screen.
- `view_objects`/`index_objects`/`fk_objects`/`trigger_objects` share the
  generic `build_object_diff<T>` helper; `function_objects` keeps a
  hand-written short-circuit for the `Unknown` case because its `kind` is a
  dynamic `routine_type` string rather than a `&'static str`. Not a defect,
  just a minor asymmetry worth a comment if touched again.

## Rejected / downgraded findings

None recorded.

## Runtime gaps

- PostgreSQL: NOT VERIFIED at runtime in this change (unit-tested only against protocol-level fixtures built from `UiSchemaSummary`/`UiTableSummary`/etc.).
- SQLite: verified at runtime — app driven headless (Xvfb + mesa-vulkan-drivers/lavapipe) against the built-in seeded sample SQLite database (`capture-sample.sqlite`), screenshot captured, see VERIFICATION.md.
- UI: only the initial/empty Schema Compare state (before "Take snapshot") was captured at runtime, at 1280x800, dark theme. Scope toggles, a populated diff table, the object-detail panel, and the report-export panel were exercised by unit tests but not captured in a runtime screenshot, given time already spent on this screen — a deliberate scope cut, consistent with prior screens (e.g. `docs/plans/active/gpui-view-editor` — see project memory `/screen-13-view.md`).
