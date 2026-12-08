# Findings

## P2 — Unbounded schema metadata can crowd the status-bar right zone

- **Evidence:** At baseline `64d7177b`, `ShellStatusbarContext::draw_identity`
  renders `schema` as an unconstrained `ui.label`; connection and database values
  have truncation paths. Audit: `LAYOUT_UPGRADE_RECOMMENDATIONS.md` §4.1.
- **Failure scenario:** A long schema identifier consumes horizontal space in
  the single-line status bar and can crowd editor/output status controls.
- **Scope:** Bound only the schema segment with `MetadataText`, retaining its full
  value through the shared tooltip. The component now allocates the measured
  display width instead of reserving its full maximum for short values.
- **Coverage:** Focused component tests pass. Runtime captures show the seeded
  SQLite schema `main`; no deterministic long-schema status-bar fixture is present.
- **Provider impact:** PostgreSQL and SQLite are both unaffected.
- **Runtime limit:** This host provides a 1280×800 logical work area. Taller
  viewport captures are capped at 838 logical points and do not satisfy the exact
  viewport gate.

## Disposition

Source fix is implemented. The audit finding is addressed in code; exact viewport
and long-schema status-bar runtime evidence remain open in `RUNTIME_VERIFY`.
