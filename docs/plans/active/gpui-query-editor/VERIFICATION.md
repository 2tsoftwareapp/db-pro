# GPUI query editor verification

State: REVIEW. Commands ran on `670e69a41e36eed3edc9b382222f5459ab8bc3a1`.

## Commands

| Command | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo check --release --locked -p db-pro-gpui` | clean |
| `cargo test --workspace --locked --no-fail-fast` | 1412 passed, 1 failed, 105 ignored |
| `cargo test -p db-pro-infrastructure` integration targets with `--include-ignored`, PostgreSQL 16 | 135 passed |
| `python3 tools/cc-scan.py . --fail-on error` | exit 0, no errors |

The failure is `delete_secret_reports_a_store_that_could_not_delete`. It needs a read-only directory, which
does not restrict the root user of the test container. This change does not touch that code.

The integration run left out the MySQL, SQL Server and SSH backup targets, which need other servers.

## Runtime (Linux, Xvfb, software Vulkan, debug build)

| Check | Provider | Result |
|---|---|---|
| Run All with per-statement progress, result tabs, paging | PostgreSQL 16 | PASS |
| Next page fetched from the server (200 to 400 rows) | PostgreSQL 16 | PASS |
| Stop with Esc and with the button; the server session ends | PostgreSQL 16 | PASS |
| Explain, plan beside messages | PostgreSQL 16, SQLite | PASS |
| Error with SQLSTATE and HINT, Apply Fix, then Retry succeeds | PostgreSQL 16 | PASS |
| Error with SUGGESTION and the Apply Fix button | SQLite | PASS |
| Ask AI to Fix and Logic fill the Agent prompt without sending | PostgreSQL 16 | PASS |
| Record drawer, history, parameters, destructive confirmation | PostgreSQL 16 | PASS |
| Results, light and dark | PostgreSQL 16, SQLite | PASS |

Each provider was seen at 1280x800, 1440x900 and 1920x1080, but not every size in both themes. The
Stop rows and the size and theme rows were checked on `1bbbbb5`, the last code change on this branch. The other
rows were checked on the working tree shortly before it.

After merging the explorer (#668) from `main`: fmt, clippy and cc-scan are clean, the workspace tests pass
except for the same root-only failure, and Run All with the explorer open was checked on PostgreSQL 16.

## Not verified
- macOS and Windows.
- MySQL, SQL Server and Oracle at runtime.
- Sending a prompt to a real AI provider.
- Stopping a running statement on SQLite.
