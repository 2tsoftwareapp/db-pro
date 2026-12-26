# GPUI query history verification

State: REVIEW. The commands ran after merging main at `8058649` (data grid, #671).

## Commands

| Command | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo check --release --locked -p db-pro-gpui` | clean |
| `cargo test --workspace --locked --no-fail-fast` | 1533 passed, 1 failed, 107 ignored |
| `python3 tools/cc-scan.py . --fail-on error` | exit 0, no errors |

The failure is `delete_secret_reports_a_store_that_could_not_delete`. It needs a read-only directory, which
does not restrict the root user of the test container. This change does not touch that code.

## Runtime (Linux, Xvfb, software Vulkan, debug build)

| Check | Provider | Result |
|---|---|---|
| Success, error with SQLSTATE and cancelled runs listed with details | PostgreSQL 16 | PASS |
| Stop an endless query with Esc; it is listed as cancelled | SQLite | PASS |
| Search by SQLSTATE, no match, Clear search | PostgreSQL 16 | PASS |
| Arrow keys, Home and End over 500 seeded entries | PostgreSQL 16 | PASS |
| Enter inserts the SQL and nothing runs; Open as new tab | PostgreSQL 16 | PASS |
| Run All shortcut with the history in front runs nothing | PostgreSQL 16 | PASS |
| A table opens over the history; Ctrl+W closes the history | PostgreSQL 16 | PASS |
| Loading, load error with Retry, failed reload | metadata database locked or altered by hand | PASS |

Opening a table, search and insert were checked again after the merge. The other rows ran before it.

Not run: macOS, Windows, MySQL, SQL Server, Oracle, and the Copy button.
