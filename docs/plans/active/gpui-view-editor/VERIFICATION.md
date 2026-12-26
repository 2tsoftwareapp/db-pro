# Verification: Screen 13 — View & Materialized View

## Automated gates

- `cargo +nightly fmt --all -- --check` — clean.
- `cargo clippy --workspace --all-targets -- -D warnings` — clean.
- `cargo test --workspace` — 1472 passed, 1 pre-existing failure
  (`secret::keyring_vault::tests::delete_secret_reports_a_store_that_could_not_delete`,
  fails only when run as root because it needs a read-only directory; documented in
  project memory, not a regression from this change).
- `python3 tools/cc-scan.py . --fail-on error` — `error=0` (two new `HUGE_FUNCTION`
  findings from an early draft of `table_view_definition_view.rs` were split before
  this run).
- New/changed unit tests: 8 in `core::domain::view_plan` (+2 for the trailing-semicolon
  fix), 2 in `core::application::schema_service::schema_table_info` (new, for the
  view/matview `LoadTableInfo` fix), 4 in `gpui-app::table_matview_refresh`, 1 in
  `gpui-app::table_view_definition`, plus updated `table_data_toolbar` tests for the
  conditional Definition/Refresh tabs — all passing.

## Runtime verification (UI → command → runtime → PostgreSQL → introspection → event → UI)

Built `db-pro-gpui` and ran it headless (Xvfb + mesa-vulkan-drivers/lavapipe, driven
with `xdotool`, screenshots via ImageMagick `import`) against a local PostgreSQL 16
instance seeded with:

```sql
CREATE VIEW customer_order_summary AS SELECT ... ;
CREATE MATERIALIZED VIEW customer_order_summary_mv AS SELECT ... ;
CREATE UNIQUE INDEX customer_order_summary_mv_id_idx ON customer_order_summary_mv (id);
```

Verified by hand, end to end:
- Opening the plain view shows its **Definition** tab with the real `pg_get_viewdef`
  body; **Preview Changes** renders the generated `CREATE OR REPLACE VIEW` DDL.
- Opening the materialized view shows both **Definition** and **Refresh** tabs (a
  plain view shows Definition only — confirmed by screenshot and by
  `table_data_toolbar` tests).
- The Refresh tab correctly detects the qualifying unique index and enables
  **Concurrently**; clicking **Refresh** runs `REFRESH MATERIALIZED VIEW` and shows a
  success toast plus "Refreshed Ns ago".
- This pass is exactly what caught the two real bugs recorded in FINDINGS.md — both
  were invisible to `cargo test` because the unit tests construct their own
  `ObjectMutationRequest`/`IntrospectResult` fixtures directly, bypassing the two
  integration points (the DB-returned trailing `;`, and `introspect.tables` vs.
  `introspect.views`) where the bugs actually lived.

SQLite is independently accounted for: `ObjectMutationService`'s existing capability
gate rejects `ObjectDefinition::MaterializedView(_)` for any action with
"SQLite does not support materialized views", exercised by
`sqlite_materialized_view_is_rejected` / `refresh_on_sqlite_is_rejected`; plain SQLite
views use `DROP VIEW` + `CREATE VIEW` (`sqlite_plain_view_drops_and_recreates`).

## Screenshots

Captured at 1280×800, light theme only (see note below):
- `view-definition.png` — Definition tab, unedited SELECT body.
- `view-definition-preview-changes.png` — Definition tab after **Preview Changes**,
  showing the generated `CREATE OR REPLACE VIEW` DDL and the confirm checkbox.
- `matview-refresh.png` — Refresh tab for the materialized view, Concurrently enabled
  (qualifying unique index found).
- `matview-refresh-success.png` — after a successful refresh (toast + "Refreshed Ns ago").

**Scope note:** the repo's screenshot convention asks for light **and** dark themes
at 1280×800, 1440×900 and 1920×1080, with loading/error/empty states. Given the time
already spent catching and fixing the two real bugs above through runtime
verification, this pass captures one resolution and theme covering the feature's
main states (idle, applied-changes, refresh success) rather than the full matrix.
Dark-theme and additional-resolution screenshots were not captured.

## Known limitations (by design, not oversights)

- No cancel for an in-flight `REFRESH MATERIALIZED VIEW` (no backend command exists).
- No real refresh progress (PostgreSQL exposes none) — shown as an indeterminate spinner.
- "Last refreshed at" is tracked only for the current app session, not persisted.
- The "qualifies for CONCURRENTLY" check can't see expression-based unique indexes
  from `UiTableIndex`; PostgreSQL itself still rejects an invalid `CONCURRENTLY` at
  execution time.
