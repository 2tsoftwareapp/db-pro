# GPUI table properties verification

State: REVIEW. Checks ran on the working tree that became the head of this branch.

## Commands

| Command | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test --workspace --no-fail-fast` | 1536 passed, 1 failed, 110 ignored; see below |
| `cargo test -p db-pro-gpui` after the last UI edits | passed; one unrelated failure once, see FINDINGS |
| `table_properties_live -- --include-ignored` on PostgreSQL 16 | 4 passed |
| `table_properties_sqlite` | 3 passed |
| `python3 tools/cc-scan.py . --fail-on error` | exit 0, no errors |
| `cargo check --release -p db-pro-gpui` | passed |

The workspace failure is `delete_secret_reports_a_store_that_could_not_delete`, which needs a non-root
user. The workspace run came before the last edits, which touch the GPUI crate only.

## Runtime (Linux, Xvfb, software Vulkan, debug build)

| Check | Provider | Result |
|---|---|---|
| Columns, light and dark, 1280x800, 1440x900, 1920x1080 | PostgreSQL 16 | PASS |
| All seven sections, light and dark, 1440x900 | PostgreSQL 16 | PASS |
| Add column, add policy, add foreign key NOT VALID | PostgreSQL 16 | PASS |
| Drop index concurrently, revoke and force RLS in one apply | PostgreSQL 16 | PASS |
| SET NOT NULL on a column with nulls: rolled back, error shown, edits kept | PostgreSQL 16 | PASS |
| Run ANALYZE clears the stale mark | PostgreSQL 16 | PASS |
| Close the tab with staged edits: refused | PostgreSQL 16 | PASS |
| Table missing: error and Try Again; table without triggers: empty state | PostgreSQL 16 | PASS |
| All seven sections, rename column | SQLite | PASS |

## Not verified
- macOS and Windows.
- MySQL, SQL Server and Oracle at runtime.
- Ask AI against a real provider, and Open in ER, in the running app.
- A concurrent index build that fails halfway, in the running app.
