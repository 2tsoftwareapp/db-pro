# GPUI DDL Viewer verification

State: REVIEW. Code under test: `12a8333eba681b7f36ccd3d39fa1c4f120c6bb46`.

## Commands

| Command | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo check --release --locked -p db-pro-gpui` | clean |
| `cargo test --workspace --no-fail-fast` | 1459 passed, 1 failed, 106 ignored |
| `cargo test -p db-pro-gpui` | 306 passed |
| `cargo test -p db-pro-infrastructure --test pg_integration -- --ignored`, PostgreSQL 16 | 47 passed |
| `python3 tools/cc-scan.py . --fail-on error` | exit 0, no errors |

The workspace run came before the last two small fixes, which touch `table_ddl.rs` and tests only; the GPUI
and PostgreSQL rows ran after them. The failure is `delete_secret_reports_a_store_that_could_not_delete`: it
needs a read-only directory, which does not restrict the root user of the test container.

The MySQL and SQL Server integration tests were updated for the new return type and compile, but were not run.

## Runtime (Linux, Xvfb, software Vulkan, debug build)

| Check | Provider | Result |
|---|---|---|
| Table DDL, notice, tag, summary | PostgreSQL 16, SQLite | PASS |
| View DDL, no keys section | PostgreSQL 16 | PASS |
| Copy SQL notice; copy of a selection pasted into a query tab | PostgreSQL 16 | PASS |
| Open in Query fills a tab and does not run it | PostgreSQL 16 | PASS |
| Open the DDL of a table in another schema from the summary | PostgreSQL 16 | PASS |
| Open in Schema ER, then return to the DDL | PostgreSQL 16 | PASS |
| Hide the summary | PostgreSQL 16 | PASS |
| Reload shows a column added outside the app | PostgreSQL 16 | PASS |
| Dropped view and table: error, actions disabled, Retry works once the table exists again | PostgreSQL 16 | PASS |
| Server stopped: alert above the DDL from before | PostgreSQL 16 | PASS |
| Delete does nothing to the hidden grid; Escape returns to the grid | PostgreSQL 16 | PASS |

Sizes and themes: PostgreSQL at 1280x800 dark, 1440x900 dark and light; SQLite at 1440x900 dark and
1920x1080 light. macOS and Windows were not checked.
