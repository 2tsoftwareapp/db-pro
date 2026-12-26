# Plan: Screen 13 — View & Materialized View

## Goal

Replace the read-only DDL-only view of a view/materialized view with an editable
Definition tab (validate, preview, generated-DDL diff, confirm + apply) and a
dedicated Refresh tab for materialized views (normal vs. concurrent refresh,
dependencies, honest status), per Stitch screens 21 and 22 and SCREENS.md row 13.

## Scope

In scope:
- `Definition` preview tab: edit the SELECT body, Validate (EXPLAIN, no execution),
  Preview (50) (runs in a new query tab), Preview Changes (typed DDL plan via
  `ObjectMutationService`), confirm checkbox + Review & Apply (`ExecuteDdl`).
- `Refresh` preview tab (materialized views only): Normal vs. Concurrently radio,
  gated on an existing qualifying unique index; dependencies list; honest status
  (indeterminate spinner, session-local last-refreshed time, no fabricated progress).
- Explorer right-click: `Edit View/Materialized View Definition` opens the Definition
  tab; new `Refresh Materialized View…` action opens the Refresh tab.
- Core: `build_create_or_replace_view`, `build_refresh_materialized_view(..., concurrently)`,
  `ViewDefinition.concurrently`, `Alter` statements for views (CREATE OR REPLACE on
  Postgres, DROP+CREATE otherwise/for materialized views), `view_plan.rs` planning helpers.

Out of scope (documented limitations, not silently dropped):
- Cancelling an in-flight refresh — no backend command exists for it.
- Real refresh progress/percentage — PostgreSQL exposes none.
- Detecting expression-based unique indexes — `UiTableIndex` only carries column
  lists; Postgres itself still rejects an invalid `CONCURRENTLY` at execution time.

## Approach

Reuse existing, tested machinery instead of duplicating it:
- Validate/Preview delegate to the Query Editor's own `open_sql` + `explain`/`run_script`.
- Dependencies and the qualifying-unique-index check reuse the `UiTableInfo` already
  loaded by `LoadTableInfo` for every open table/view tab — no new protocol wiring.
- DDL planning reuses `ObjectMutationService::plan_for_driver`, which already
  capability-gates SQLite (no materialized views) with a clear reason.

## Risks

- Driver capability gating depends on choosing the correct outer `ObjectDefinition`
  enum variant (`View` vs `MaterializedView`) — a bug here was caught by a unit test
  (see FINDINGS.md) and fixed before implementation continued.
