# Agent evidence — MongoDB document provider

## 1. Claim

| Field | Value |
|---|---|
| Agent identity | Codex / implementation |
| Issue(s) | W2-11 `provider-mongodb` |
| Task state | In Progress (`RUNTIME_VERIFY` in feature lifecycle) |
| Baseline SHA | `7471b00fb4aaf94e8dc3432884714228297687c2` |
| Branch / PR | `main`; MongoDB provider already merged, PR n/a for this verification pass |
| Scope interpretation | Shared document port plus MongoDB adapter, runtime routing, and egui/GPUI connection and document surfaces. |
| Out of scope | Insert/delete, nested or bulk edit, SQL translation, moving third-party drivers into `vendor/`. |

## 2. Progress checkpoint

- Current implementation SHA: `5b830e2ca9dbaf6a33a935a2503a7e085d735d07` (MongoDB workbench verification update on `main`).
- Completed: standard URI connect/auth, database/collection browse, BSON-safe find and bounded aggregate, confirmed top-level field edit with conflict checks, both native UI implementations.
- Remaining: live SRV DNS/cluster run, full final-source egui matrix recapture, independent review and provider-specific PostgreSQL/SQLite runtime checks.
- Findings: P0 0, P1 0 known; P2 verification gaps for SRV and remaining runtime gates. No independent review verdict is claimed.
- Tests: `cargo +1.100.1 test --workspace -q` exit 0; `DB_PRO_TEST_MONGODB_URI=mongodb://127.0.0.1:62070 DB_PRO_TEST_MONGODB_ADMIN_URI=mongodb://127.0.0.1:62070 cargo +1.100.1 test -p db-pro-infrastructure --test mongodb_live -q` 2 passed, 0 failed; `cargo +1.100.1 test -p db-pro-gpui --bin db-pro-gpui -q` 135 passed, 0 failed.
- Fixture: disposable Docker `mongo:8.0` on `127.0.0.1:62070`. No SRV fixture was available.

## 3. Implementation handoff / review request

| Field | Value |
|---|---|
| Exact SHA | `5b830e2ca9dbaf6a33a935a2503a7e085d735d07` |
| Commit list | `792feb2a` document port and adapter foundation; `dafb7338` full native provider and runtime path; `f90b20c2` egui MongoDB chrome and capture states; `5b830e2ca9dbaf6a33a935a2503a7e085d735d07` native workbench visual states |
| File / surface inventory | Initial per-file inventory below at `dafb7338`; follow-up `git diff --name-status dafb7338..f90b20c2` changes seven app/native capture files. |
| Acceptance mapping | Port: `crates/core/src/ports/document_connector.rs`; adapter and live tests: `crates/infrastructure/src/mongodb/`; service/worker: `crates/core/src/application/document_service.rs`, `crates/runtime/src/worker.rs`; egui: `crates/app/src/document_workbench_*`; GPUI: `crates/gpui-app/src/mongodb_workbench.rs`. |
| Commands and counts | Workspace test exit 0 at `dafb7338` (app 829/829, core 830/830, infrastructure unit 258/258 plus 9 ignored); app retest 829/829 at `f90b20c2`; live Mongo 2/2; GPUI bin 135/135; workspace check exit 0; nightly fmt exit 0; native release build exit 0; GPUI build exit 0; relaxed workspace clippy exit 0; scoped `cc-scan` 0 errors, 15 warnings. |
| CI run IDs / status | Not run; branch remains local. |
| Known limitations | SRV not live-verified; GPUI workbench matrix and egui edit controls captured with synthetic data; only top-level single-document field edit is in scope. |
| Migrations / config implications | New optional `mongo` field in persisted `ConnectionConfig`; password remains in `SecretStore`; MongoDB URI metadata must be credential-free. |
| Out-of-scope changes | None. |

Strict `clippy --workspace --all-targets -- -D warnings` failed on two inherited warnings in unchanged files (`manual_div_ceil` in UI metadata text and `obfuscated_if_else` in agent actions). With only these two warning classes allowed, the same workspace command passed. The repo's `.skills/clean-code/scripts/clean-code-scan.sh` path does not exist in this checkout; scoped `tools/cc-scan.py` was run instead.

At `f90b20c2`, egui workbench normal/empty/loading/error captures were generated in Light/Dark; normal ran at three sizes and other states at 1280×800. Initial screenshots exposed stale SQL sidebar and status chrome; the follow-up commit hides SQL actions and status when MongoDB is active. At `5b830e2ca9dbaf6a33a935a2503a7e085d735d07`, GPUI workbench normal/loading/error/empty states were captured in both themes (normal at three sizes), and egui edit controls were captured. Error states were recaptured after suppressing contradictory empty messages. The shipped egui app was launched from the refreshed debug build.

### File inventory

| File at `dafb73385b7065680ff95bb714b47354eeedcd34` | Change |
|---|---|
| `Cargo.lock` | Pinned dependencies or exposed crate dependency. |
| `crates/app/src/agent/tests/agent_destructive_confirmation_view_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/app/app_modules.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/app/app_state.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/app/mod.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/app/tests/app_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/connection/config.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/connection/form_fields.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/connection/logic.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/connection/mapper.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/connection/tests/catalog_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/connection/view.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/diagram_surface/tests/diagram_view_design_apply_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/document_workbench_state.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/document_workbench_view.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/explorer/tests/explorer_connection_row_view_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/explorer/tests/explorer_connections_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/explorer/tests/explorer_navigation_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/query_workbench/tests/query_view_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/result_grid/result_grid_export.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/runtime/event_router.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/settings/tests/settings_view_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/settings/tests/shortcut_catalog_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/table/tests/table_fk_lookup_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/table/tests/table_layout_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/table/tests/table_row_edit_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/table/tests/table_row_identity_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/tests/document_workbench_state_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/tools/saved_task_sql.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/tools/tests/tasks_view_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/visual_query_builder/tests/visual_query_builder_view_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/app/src/workspace/data_cleanup_capture.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/workspace/workspace_actions.rs` | egui connection form, capture, and document workbench. |
| `crates/app/src/workspace/workspace_view.rs` | egui connection form, capture, and document workbench. |
| `crates/core/Cargo.toml` | Pinned dependencies or exposed crate dependency. |
| `crates/core/src/application/audit_service.rs` | Document service, connection lifecycle, or SQL operation gating. |
| `crates/core/src/application/backup_service.rs` | Document service, connection lifecycle, or SQL operation gating. |
| `crates/core/src/application/connection_service.rs` | Document service, connection lifecycle, or SQL operation gating. |
| `crates/core/src/application/connection_update.rs` | Document service, connection lifecycle, or SQL operation gating. |
| `crates/core/src/application/document_service.rs` | Document service, connection lifecycle, or SQL operation gating. |
| `crates/core/src/application/driver_dialect.rs` | Document service, connection lifecycle, or SQL operation gating. |
| `crates/core/src/application/mod.rs` | Document service, connection lifecycle, or SQL operation gating. |
| `crates/core/src/application/monitoring_service.rs` | Document service, connection lifecycle, or SQL operation gating. |
| `crates/core/src/application/monitoring_snapshot.rs` | Document service, connection lifecycle, or SQL operation gating. |
| `crates/core/src/application/table_sql_templates.rs` | Document service, connection lifecycle, or SQL operation gating. |
| `crates/core/src/application/tests/backup_service_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/application/tests/connection_service_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/application/tests/document_service_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/application/tests/export_service_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/application/tests/monitoring_service_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/application/tests/query_service_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/application/tests/rls_service_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/application/tests/schema_service_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/application/tests/table_data_service_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/application/tests/user_service_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/domain/capabilities.rs` | Driver metadata, URI validation, and capability handling. |
| `crates/core/src/domain/capabilities/capability_limitations.rs` | Driver metadata, URI validation, and capability handling. |
| `crates/core/src/domain/capabilities/capability_presets.rs` | Driver metadata, URI validation, and capability handling. |
| `crates/core/src/domain/cloud_presets.rs` | Driver metadata, URI validation, and capability handling. |
| `crates/core/src/domain/connection.rs` | Driver metadata, URI validation, and capability handling. |
| `crates/core/src/domain/connection_diagnostics.rs` | Driver metadata, URI validation, and capability handling. |
| `crates/core/src/domain/sql_syntax.rs` | Driver metadata, URI validation, and capability handling. |
| `crates/core/src/domain/tests/connection_diagnostics_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/domain/tests/connection_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/core/src/ports/document_connector.rs` | Document provider port and public exports. |
| `crates/core/src/ports/mod.rs` | Document provider port and public exports. |
| `crates/core/src/ports/tests/document_connector_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/gpui-app/src/app/capture.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/app/connection_editor_view.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/app/connection_fields.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/app/connection_menu.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/app/runtime_events.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/app/tests/connection_menu_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/gpui-app/src/app/workspace.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/app/workspace_section.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/connection_editor.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/main.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/mongodb_workbench.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/query_workbench.rs` | GPUI connection form, capture, and document workbench. |
| `crates/gpui-app/src/saved_tasks/tests/saved_tasks_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/gpui-app/tests/gpui_ui_smoke_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/Cargo.toml` | Pinned dependencies or exposed crate dependency. |
| `crates/infrastructure/benches/sqlite_benchmarks.rs` | MongoDB adapter and composite provider routing. |
| `crates/infrastructure/src/backup/tests/pg_dump_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/src/backup/tests/sqlite_backup_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/src/connector.rs` | MongoDB adapter and composite provider routing. |
| `crates/infrastructure/src/lib.rs` | MongoDB adapter and composite provider routing. |
| `crates/infrastructure/src/mongodb/connector.rs` | MongoDB adapter and composite provider routing. |
| `crates/infrastructure/src/mongodb/mod.rs` | MongoDB adapter and composite provider routing. |
| `crates/infrastructure/src/mongodb/tests/connector_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/src/postgres/tests/connector_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/src/tests/connector_tunnel_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/data_diff_smoke.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/integration.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/mongodb_live.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/multistatement_transaction_control.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/mysql_fixture_matrix.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/mysql_integration.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/pg_custom_restore_security.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/pg_integration.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/pg_object_identity.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/pg_plain_restore_security.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/provider_contract_conformance.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/schema_columns_atomicity_regression.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/schema_indexes_runtime_verification.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/schema_relations_runtime_verification.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/schema_triggers_runtime_verification.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/sqlserver_integration.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/ssh_backup_runtime_verification.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/infrastructure/tests/table_edit_concurrency.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/native-app/src/capture.rs` | egui connection form, capture, and document workbench. |
| `crates/native-app/src/main.rs` | egui connection form, capture, and document workbench. |
| `crates/protocol/src/runtime_connection_types.rs` | UI and runtime command/event contract. |
| `crates/protocol/src/runtime_protocol.rs` | UI and runtime command/event contract. |
| `crates/protocol/src/runtime_schema_types.rs` | UI and runtime command/event contract. |
| `crates/protocol/src/tests/mod_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/runtime/src/agent/tests/agent_orchestrator_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/runtime/src/api.rs` | Runtime command dispatch and document service wiring. |
| `crates/runtime/src/lib.rs` | Runtime command dispatch and document service wiring. |
| `crates/runtime/src/tests/worker_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/runtime/src/worker.rs` | Runtime command dispatch and document service wiring. |
| `crates/ui-adapter/src/translate/tests/translate_cmd_tests.rs` | Updated fixtures or coverage for the MongoDB contract. |
| `crates/ui-adapter/src/translate/translate_cmd.rs` | UI-to-runtime command/event translation. |
| `crates/ui-adapter/src/translate/translate_evt.rs` | UI-to-runtime command/event translation. |
| `docs/plans/STATUS.md` | Feature plan, status, or verification evidence. |
| `docs/plans/active/mongodb-provider/CHECKLIST.md` | Feature plan, status, or verification evidence. |
| `docs/plans/active/mongodb-provider/FINDINGS.md` | Feature plan, status, or verification evidence. |
| `docs/plans/active/mongodb-provider/PLAN.md` | Feature plan, status, or verification evidence. |
| `docs/plans/active/mongodb-provider/VERIFICATION.md` | Feature plan, status, or verification evidence. |
| `docs/superpowers/plans/2026-12-10-mongodb-provider.md` | Feature plan, status, or verification evidence. |

## 4. Review outcome

| Field | Value |
|---|---|
| Reviewed SHA | n/a — independent review pending |
| Verdict | n/a |
| P0 / P1 / P2 counts | n/a; implementation self-check found no known P0/P1, runtime verification gaps remain |
| Findings | n/a |
| CI disposition | Not run; no PR published |
| Next task(s) unblocked | Review at `5b830e2ca9dbaf6a33a935a2503a7e085d735d07`; live SRV and PostgreSQL/SQLite provider checks |

## 5. Research / audit handoff

n/a — this is an implementation handoff; design research is in `docs/superpowers/specs/2026-12-10-mongodb-provider-design.md`.

## 6. Tổng kết (Vietnamese summary)

Đã thêm contract document dùng chung, adapter MongoDB và luồng UI/runtime cho egui và GPUI. Kiểm tra live URI thường và xác thực tách riêng đã qua. Đã chụp workbench GPUI ở các trạng thái chính và điều khiển sửa trường trong egui, rồi mở app native bản mới. Chưa xác nhận kết nối SRV trên cluster thật hoặc hoàn tất review độc lập và kiểm tra runtime PostgreSQL/SQLite, nên feature vẫn ở `RUNTIME_VERIFY`.
