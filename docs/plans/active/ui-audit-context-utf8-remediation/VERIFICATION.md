# Verification

## Source baseline and working tree identity

- Audit baseline HEAD: `80b827ecdcdcbabf93783812e7d2f75fad45db7f`.
- Audit finding source: `docs/ui-audit/2026-12-07-consolidated-ui-audit/AGENT_EVIDENCE.md` at `7581f69989666dc2e524f06b21cb90bf03245351`.
- Implementation commit: `c21c3e0501c01494ea9fd79dd5275c3cc6485cb1` on `main` per owner override.
- Exact changed-source blob IDs at verification time are listed in `AGENT_EVIDENCE.md`.
- Repository-local memory reviewed: `MEM-20261207-query-document-connection-context` and `MEM-20261207-utf8-byte-slice-preview-panic`.

## Automated checks

| Command | Result |
|---|---|
| `cargo +1.100.1 fmt --all` | PASS, exit 0 |
| `cargo +1.100.1 fmt --all -- --check` | PASS, exit 0 |
| `cargo +1.100.1 check -p db-pro-app` | PASS, exit 0 |
| `cargo +1.100.1 test -p db-pro-app` | Parallel run: 818 passed / 1 failed / 0 ignored, exit 101; only failure was the pre-existing shell-output test `shell_tasks_stream_and_cancel_579`. |
| `cargo +1.100.1 test -p db-pro-app -- --test-threads=1` | PASS, 819 passed / 0 failed / 0 ignored, exit 0; doc-tests 0 |
| `cargo +1.100.1 test -p db-pro-app shell_tasks_stream_and_cancel_579` | PASS, 1 passed / 0 failed / 0 ignored, exit 0 when run alone. |
| `cargo +1.100.1 test -p db-pro-app dialect_uses_the_document_bound_driver` | PASS, 1 passed / 0 failed / 0 ignored, exit 0. |
| `cargo +1.100.1 test -p db-pro-ui truncate_ellipsis_preserves_unicode_boundaries` | PASS, 1 passed / 0 failed / 0 ignored, exit 0 |
| `bash scripts/check-ui-architecture.sh` | PASS, `UI architecture boundary: PASS` |
| `cargo +1.100.1 build --release --locked -p db-pro-native --features capture` | PASS, optimized release build, exit 0 |
| `cargo +1.100.1 build --release --locked -p db-pro-native` | PASS, optimized release build, exit 0 |
| `git diff --check` | PASS, exit 0 |

## Skill installation check

The separate UX skill request is also validated: `bash .agents/scripts/validate-skills.sh .agents/skills` passed, checking 71 skills and 14 template references. Installed `.agents/skills/ui-ux-pro-max/` and `.agents/skills/ux-writing/` are registered in the README and `skills-lock.json`.

The first run of `query_dispatch_uses_the_document_connection_driver` exposed an incorrect test expectation (`TOP (10)`); implementation output follows the existing SQL Server form `TOP 10`. After correcting the assertion, the query binding test passed. The final serial full app suite includes the dispatch, destructive-target, Agent-context, export-context and document-dialect checks. The parallel suite's lone shell-output failure also passes alone and is the same unrelated environment-sensitive test noted in prior project evidence; serial full suite passed.

## Provider/runtime matrix

| Provider | Automated evidence | Live provider evidence | Status |
|---|---|---|---|
| PostgreSQL | App dispatch/format tests only | Disposable PostgreSQL 18 fixture: `pg_integration` 43 passed / 1 failed; parameterized query/schema tests passed | Partial; unrelated concurrent-index introspection test failed |
| SQLite | Document-bound parameter-count test and Agent/export context tests | `cargo +1.100.1 test -p db-pro-runtime execute_query_returns_a_row_from_a_sqlite_file` → 1 passed / 0 failed | Partial; SQLite runtime worker path passed, app-to-runtime bound-query path not exercised end-to-end |

The PostgreSQL container `db-pro-audit-pg-verify` used a disposable database, loaded `fixtures/postgres/001_schema.sql` and `002_seed.sql`, and was removed after the run; port 15434 returned no response afterward. PostgreSQL parameterized transaction and active-query-schema runtime tests passed. The sole failing integration test was `pg_introspection_survives_concurrent_index_churn` with `cache lookup failed for attribute 1 of relation 16667`; it is outside this remediation and was not changed. These provider tests do not compose app dispatch and runtime worker into one end-to-end path.

## Native UI visual evidence

`db-pro-native` was built with the deterministic capture feature. ER diagram captures were generated in both themes and retained under `captures/` (see `captures/CAPTURE-MANIFEST.md`):

- 1280×800 logical request: `captures/ui-audit-diagram-{dark,light}-1280.png` (2560×1600 physical pixels each).
- 1440×900 request: `captures/ui-audit-diagram-{dark,light}-1440.png` (exact 1440×900 pixels).
- 1920×1080 request: `captures/ui-audit-diagram-{dark,light}-1920.png` (exact 1920×1080 pixels).

All six diagram captures at 1280×800, 1440×900 and 1920×1080 were visually inspected in light and dark; controls and diagram content remain within the viewport. The 1440/1920 captures used a temporary supported macOS display mode, which was restored afterward. The destructive confirmation fixture was captured dark at 1280×800 as `captures/ui-audit-destructive-dark-1280.png` and visually inspected. Its capture helper uses a fixed sample target label, so the new document-bound target selection itself is verified by `destructive_statement_is_held_until_it_is_confirmed`, not by that screenshot.

Light-theme destructive confirmation evidence and loading/error/empty variants remain pending. The provider tests are live provider/runtime evidence, but do not compose app dispatch and the runtime worker into one end-to-end path. Keep the lifecycle at `RUNTIME_VERIFY` until required UI states and the remaining end-to-end gate are supplied.
