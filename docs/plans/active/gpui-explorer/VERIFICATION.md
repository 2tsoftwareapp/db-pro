# GPUI database explorer verification

State: REVIEW. Checks ran on the working tree that became the first commit of this branch.

## Commands

| Command | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace --no-fail-fast` | 1 failure, see below |
| `pg_integration -- --ignored` on PostgreSQL 16 | 46 passed |
| `python3 tools/cc-scan.py . --fail-on error` | exit 0, no errors |

The failure is `delete_secret_reports_a_store_that_could_not_delete`, which needs a non-root user. After
the final cleanup the core, protocol, runtime, ui-adapter and gpui-app tests were run again and passed.

## Runtime (Linux, Xvfb, software Vulkan, debug build)

| Check | Provider | Result |
|---|---|---|
| Tree and table menu, light and dark, 1280x800, 1440x900, 1920x1080 | PostgreSQL 16 | PASS |
| Filter, no match, refresh, server stopped (error and Retry) | PostgreSQL 16 | PASS |
| Filter by column, sort, distinct values, execute function, schema DDL, Schema ER | PostgreSQL 16 | PASS |
| Drop column and materialized view, truncate refused, truncate CASCADE | PostgreSQL 16 | PASS |
| Production guard message in the dialog, identity sequence protected from Delete | PostgreSQL 16 | PASS |
| Two selected tables open the batch menu | PostgreSQL 16 | PASS |
| Schema and table menus, disabled reasons, drop table | SQLite | PASS |

## Not verified
- macOS and Windows.
- Writing the exported file: the test display has no file dialog.
- MySQL, SQL Server and Oracle at runtime.
