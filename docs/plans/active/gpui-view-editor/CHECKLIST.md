# Checklist: Screen 13 — View & Materialized View

- [x] Read SCREENS.md row 13, Stitch screens 21/22, repo rules.
- [x] Recon existing DDL viewer, object-mutation builders, RLS/Destroy dialog patterns.
- [x] `ddl_builder`: `build_create_or_replace_view`, `build_refresh_materialized_view(.., concurrently)`.
- [x] `ViewDefinition.concurrently` field; `object_mutation_builders` Alter/Refresh arms.
- [x] `view_plan.rs` + unit tests (8 tests, including the SQLite capability-gate bug fix).
- [x] `TablePreviewMode::Definition` + `TablePreviewMode::Refresh` tabs.
- [x] `table_view_definition.rs` / `table_view_definition_view.rs` (Validate, Preview, plan, apply).
- [x] `table_matview_refresh.rs` / `table_matview_refresh_view.rs` (mode choice, status, dependencies).
- [x] `table_data_toolbar.rs`: conditional tabs by `RelationKind`, honest object-kind label.
- [x] Explorer right-click: `EditView` repointed to Definition tab, new `RefreshMaterializedView` action.
- [x] Unit tests for all new modules (27 targeted tests, incl. style-guard literal-px budget).
- [x] `cargo +nightly fmt --all -- --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace` (one pre-existing, documented root-environment failure unrelated to this change)
- [x] `python3 tools/cc-scan.py . --fail-on error` (0 errors; split two HUGE_FUNCTION findings in new code)
- [x] Drove the built app headless against a seeded PostgreSQL DB (not just unit tests);
      caught and fixed 2 real bugs (trailing `;` in loaded view SQL; `LoadTableInfo` never
      resolving views/materialized views) with new regression tests for both.
- [x] Screenshots at 1280x800, light theme (Definition tab, Preview Changes, Refresh tab
      idle + after a successful refresh) — scoped down from the full
      light/dark × 3-resolution matrix given time constraints; see VERIFICATION.md.
- [ ] Push branch, open PR as ready for review, attach screenshots
