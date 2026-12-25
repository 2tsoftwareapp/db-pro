# GPUI app shell verification

State: REVIEW. Everything below ran on `c8aa6335b5321f504d225c3ae587979542200540` unless noted.

## Commands

| Command | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo test --workspace --locked --no-fail-fast` | 1364 passed, 1 failed, 105 ignored |
| `python3 tools/cc-scan.py . --fail-on error` | exit 0, no errors |

The failure is `delete_secret_reports_a_store_that_could_not_delete` in `db-pro-infrastructure`. It needs
a read-only directory, which does not restrict the root user of the test container. This change does
not touch that crate. `cargo check --workspace` passed before the merge of `469b5b4`; clippy covers it after.

## Runtime (Linux, Xvfb, software Vulkan, debug build)

| Check | Provider | Result |
|---|---|---|
| Query workspace, light and dark, 1280x800, 1440x900, 1920x1080 | SQLite | PASS |
| Two open connections, switching from the title bar, schema counts | PostgreSQL 16 and SQLite | PASS |
| Open transaction shown in the title bar and status bar | SQLite | PASS |
| Disabled rail entries and Ask AI, light and dark | MongoDB sample data, no server | PASS |
| Search opens Quick Open, theme toggle, Ask AI, app menu, notifications | SQLite | PASS |
| History and saved query drawers, ER diagram, files, services, settings | SQLite | PASS |
| Zoom 120% to 150%, window 1024x700 | SQLite | PASS with the P2 in FINDINGS.md |

All rows except the first were checked on the working tree before the merge of `469b5b4`.

## Not verified
- macOS and Windows, including the native window controls in the title bar.
- PostgreSQL integration tests (ignored without `DATABASE_URL`); no provider code changed.
