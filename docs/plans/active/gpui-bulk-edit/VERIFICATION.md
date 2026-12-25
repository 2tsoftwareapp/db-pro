# GPUI bulk edit and AI Fill verification

State: REVIEW. Code commit: `22ad051`.

## Commands

| Command | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo check --release --locked -p db-pro-gpui` | clean |
| `cargo test --workspace --locked --no-fail-fast` | 1553 passed, 1 failed, 107 ignored |
| `python3 tools/cc-scan.py . --fail-on error` | exit 0, no errors |

The failure is `delete_secret_reports_a_store_that_could_not_delete`. It needs a read-only directory, which does not
restrict the root user of the test container. This change does not touch that code.

The workspace clippy run and the release check came just before the last edit, the wording of one field hint with its
test. After it, clippy ran again for the changed crate, and the full test suite ran.

After the first review, clippy and the tests ran again for the two crates that changed (`db-pro-gpui`: 391 passed,
`db-pro-runtime`: 77 passed, 1 ignored), not for the whole workspace.

After the filter fix, workspace clippy, cc-scan and the tests of `db-pro-gpui` and `db-pro-infrastructure` ran again.
The only failure is the test named above.

## Runtime (Linux, Xvfb, software Vulkan, debug build)

| Check | Provider | Result |
|---|---|---|
| Tick rows, update several columns of 3 rows, values read back | PostgreSQL 16, SQLite | PASS |
| Update all 66 rows after sorting the page with the panel open: staged by key, then discarded | PostgreSQL 16 | PASS |
| Insert one row with enum, boolean, JSON and default columns | PostgreSQL 16 | PASS |
| Bulk insert of 25 generated rows; 2 typed rows; rows into an empty table | PostgreSQL 16, SQLite | PASS |
| JSON with an unknown column or broken syntax names the problem and cannot be staged | SQLite | PASS |
| Bulk delete needs the typed phrase and names referencing tables | PostgreSQL 16, SQLite | PASS |
| Bulk delete refused by a foreign key deletes nothing and stays staged | PostgreSQL 16 | PASS |
| AI Fill for one field, for a whole row and for a batch | PostgreSQL 16 | PASS |
| AI Fill for a whole row leaves the numbered key alone | SQLite | PASS |
| First AI request waits for consent; the request holds loaded rows only when that is ticked | PostgreSQL 16 | PASS |
| AI errors: HTTP 500, unusable value, no provider, stopped request, field edited meanwhile | both | PASS |
| Read-only connection: checkboxes and bulk actions are disabled | PostgreSQL 16 | PASS |
| Searching the loaded rows clears the ticks on screen as well; the header box follows the shown rows | PostgreSQL 16 | PASS |
| "Filter Value" on a numeric NaN, then on a float `-inf`, returns the matching rows | PostgreSQL 16 | PASS |
| "Filter Value" on text stored in a numeric column | SQLite | PASS |
| Escape closes the panel; Delete marks the ticked rows | both | PASS |

AI requests went to a local HTTPS stand-in that returns fixed values, through the app's real provider client.

The screen was seen at 1280x800, 1440x900 and 1920x1080 and in both themes, but not every size in both themes.

## Not verified
- AI Fill against a real provider, so the quality of real suggestions is unknown.
- macOS and Windows.
- MySQL, SQL Server and Oracle at runtime.
