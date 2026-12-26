# Findings: Screen 13 — View & Materialized View

## Bug caught by tests before merge

`plan_view_definition` originally always wrapped the built `ViewDefinition` in
`ObjectDefinition::View(..)`, even when `materialized: true`. SQLite's capability
gate (`sqlite_unsupported_reason`) matches on the **outer** enum variant
(`ObjectDefinition::MaterializedView(_)`), not the inner `materialized: bool` field,
so wrapping a materialized-view request in `View(..)` silently bypassed the SQLite
rejection and produced `DROP/CREATE MATERIALIZED VIEW` SQL for a driver that does not
support materialized views. Caught by
`core::domain::tests::view_plan_tests::sqlite_materialized_view_is_rejected`.
Fixed by choosing the outer variant from `request.materialized` before planning.

## Reused instead of rebuilt

- `UiTableInfo.indexes` / `.dependencies` — already loaded by the existing
  `LoadTableInfo` command for every open table/view tab; no new runtime/protocol
  wiring needed for the Refresh tab's unique-index check or dependency list.
- Query Editor's `open_sql` + `explain`/`run_script` — Validate and Preview (50) open
  a real query tab instead of re-implementing pagination/result rendering.

## Deliberate limitations (stated in the UI, not hidden)

- No cancel for an in-flight `REFRESH MATERIALIZED VIEW` — no backend command exists.
- No real refresh progress — PostgreSQL has none; shown as an indeterminate spinner.
- "Last refreshed at" is session-local only, not persisted or queried from Postgres
  (Postgres has no catalog column for it).
- The "qualifies for CONCURRENTLY" check approximates via `unique && predicate.is_none()`
  on `UiTableIndex`; it cannot see expression-based unique indexes. Postgres itself
  still rejects an invalid `CONCURRENTLY` at execution time, so this is advisory only.

## Bugs caught by driving the app against a real PostgreSQL instance

Running the built app headless (Xvfb) against a seeded PostgreSQL database — not
just unit tests — surfaced two real bugs before the PR was opened:

1. **Loaded view definitions were rejected.** `pg_get_viewdef` (used for
   `UiViewSummary.definition`) returns the SELECT body with a trailing `;`. The
   DDL builder's `validate_raw_fragment` guardrail rejects any embedded `;` as
   multi-statement smuggling, so clicking "Preview Changes" on a freshly opened,
   completely unedited view definition always failed with "select_sql must not
   contain semicolons". Fixed in `view_plan::plan_view_definition` by stripping a
   single *trailing* semicolon before planning — an embedded one (e.g.
   `SELECT 1; DROP TABLE x`) is still rejected. Covered by
   `a_trailing_semicolon_from_the_loaded_definition_is_stripped` and
   `an_embedded_semicolon_is_still_rejected`.
2. **`LoadTableInfo` 404'd for every view and materialized view.**
   `select_table_parts` only looked up `introspect.tables`, which the PostgreSQL
   introspector populates for `relkind IN ('r', 'p')` only (ordinary/partitioned
   tables) — views and materialized views live in `introspect.views` instead, so
   opening either one in the Structure tab, or opening the Refresh tab for a
   materialized view, failed with "not found: table ...". This meant the
   Refresh tab's "qualifies for CONCURRENTLY" check and its dependency list were
   silently empty for every materialized view, even one with a real qualifying
   unique index. Fixed by having `select_table_parts` fall back to
   `introspect.views` for the table definition when no table entry matches;
   `introspect.indexes`/`.foreign_keys`/etc. were already keyed by schema+name
   and needed no change. Covered by
   `a_materialized_view_has_no_entry_in_tables_but_is_still_found`.

Both were caught precisely because the plan called for runtime verification
against a live database instead of stopping at `cargo test`.

## Environment

This container was missing `libxkbcommon-dev` / `libxkbcommon-x11-dev`, which
`db-pro-gpui`'s linked `gpui-pre-linux` crate needs; installed via `apt-get` before
tests could link.
