# GPUI export verification

State: REVIEW. Commands ran on the tree of the feature commit, before these documents were added.

## Commands

| Command | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo check --release --locked -p db-pro-gpui` | clean |
| `cargo test --workspace --locked --no-fail-fast` | 1564 passed, 1 failed, 110 ignored |
| `cargo test --locked -p db-pro-infrastructure --test pg_integration -- --include-ignored`, PostgreSQL 16 | 50 passed |
| `python3 tools/cc-scan.py . --fail-on error` | exit 0, no errors |

The failure is `delete_secret_reports_a_store_that_could_not_delete`. It needs a read-only directory, which
does not restrict the root user of the test container. This change does not touch that code.

Those fixes, and two more from the reviewer's post-merge notes (ticked rows and the row panel), made after review and CI were checked with formatting, clippy, cc-scan, the full core and runtime
tests and the export tests of the app. The other rows of the table were not run again.

The other integration targets, which need MySQL, SQL Server, Oracle, MongoDB or SSH, were not run.

## Runtime (Linux, Xvfb, software Vulkan, debug build)

| Check | Provider | Result |
|---|---|---|
| Selected rows, with NULL text and formula escaping | SQLite | PASS |
| Rows matching the search | SQLite | PASS |
| Complete query, 250,000 rows, with progress | SQLite | PASS |
| Stop leaves the existing file untouched | SQLite | PASS |
| Replace question | SQLite | PASS |
| Explorer Export Data, 250,000 rows as valid JSON | SQLite | PASS |
| Filtered table as SQL INSERT, 15,625 rows, imported again and identical | SQLite | PASS |
| Complete query as COPY, 150,000 rows, loaded with psql and identical | PostgreSQL 16 | PASS |
| Empty result writes the header only | SQLite | PASS |
| Missing folder shows an error | SQLite | PASS |
| Complete is unavailable for several statements | SQLite | PASS |

The COPY check covered numeric, timestamptz, jsonb, bytea, text with tabs, and NULL. The screen was seen at
1280x800, 1440x900 and 1920x1080 and in both themes, but not every size in both themes. Small layout and
wording fixes followed some of the checks.

## Screenshots

**Selected rows**

![Selected rows](screenshots/dark-1440x900-query-selected-rows.png)

**Export running**

![Export running](screenshots/dark-1440x900-exporting.png)

**Complete table exported**

![Complete table exported](screenshots/dark-1280x800-table-exported.png)

**PostgreSQL COPY, light theme**

![PostgreSQL COPY, light theme](screenshots/light-1440x900-postgresql-copy.png)

## Not verified
- macOS and Windows.
- MySQL, SQL Server and Oracle.
- The system file dialog behind Browse, and Show in folder.
- Refusal while a transaction is open, at runtime.
