# GPUI data grid verification

State: REVIEW. Commands ran on `0a991a9` and on its merge with `main`, `5cdbfa2`, which adds only a CI
workflow change.

## Commands

| Command | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo check --release --locked -p db-pro-gpui` | clean |
| `cargo test --workspace --locked --no-fail-fast` | 1517 passed, 1 failed, 107 ignored |
| `cargo test -p db-pro-infrastructure` integration targets with `--include-ignored`, PostgreSQL 16 | 137 passed |
| `python3 tools/cc-scan.py . --fail-on error` | exit 0, no errors |

The failure is `delete_secret_reports_a_store_that_could_not_delete`. It needs a read-only directory, which
does not restrict the root user of the test container. This change does not touch that code.

The integration run left out the MySQL, SQL Server, Oracle, MongoDB and SSH backup targets, which need other
servers.

## Runtime (Linux, Xvfb, software Vulkan, debug build)

| Check | Provider | Result |
|---|---|---|
| WHERE with AND, comparisons and suggestions | PostgreSQL 16, SQLite | PASS |
| WHERE on enum, boolean, timestamp and IS NULL | PostgreSQL 16 | PASS |
| Refused conditions explain why; "Open in Query" carries the text over | PostgreSQL 16 | PASS |
| ORDER BY box, header sort, pager, row limit menu, column list | PostgreSQL 16 | PASS |
| Edit, insert and delete, saved values read back from the database | PostgreSQL 16, SQLite | PASS |
| A failed batch (foreign key) saves nothing and stays staged | PostgreSQL 16 | PASS |
| Conflict on a changed row: restage my value | PostgreSQL 16 | PASS |
| Conflict on a changed row: keep the database value | SQLite | PASS |
| Conflict on a deleted row | PostgreSQL 16 | PASS |
| Foreign key links in both directions | PostgreSQL 16 | PASS |
| Discard dialog from Revert and from closing the tab | PostgreSQL 16 | PASS |
| Read-only connection; table without a primary key | PostgreSQL 16 | PASS |
| Empty table | SQLite | PASS |
| No matching rows | PostgreSQL 16 | PASS |

The screen was seen at 1280x800, 1440x900 and 1920x1080 and in both themes, but not every size in both
themes. The rows above were checked on the working tree shortly before the commit; the last edits after them
were a refactor of the cell editor choice, covered by unit tests, and the wording of one comment line.

## Not verified
- macOS and Windows.
- MySQL, SQL Server and Oracle at runtime.
- Editing JSON from the Inspector, and the loading state, were not captured.
