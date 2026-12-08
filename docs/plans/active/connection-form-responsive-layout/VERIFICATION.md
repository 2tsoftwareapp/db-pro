# Verification

At implementation SHA `4f4c2afef56ff5d6556ed083aba1fd0b311afce0`, focused layout
tests, app check, formatting, UI architecture, release build and the
capture-enabled native build passed. The added advanced fixture launches the
dialog with SSL and SSH enabled, but the automatic screenshot remains at the
initial scroll position and does not show those panels; visual verification of
their rows is still pending.
Exact 1440×900 and 1920×1080 viewport captures are still pending because the
host caps taller captures at 838 logical points.

## Commands

| Command | Result |
|---|---|
| `cargo +1.100.1 test -p db-pro-app connection::layout::tests -- --test-threads=1` | Passed, 3 tests |
| `cargo +1.100.1 check -p db-pro-app` | Passed |
| `cargo +1.100.1 build --locked -p db-pro-native --features capture` | Passed |
| `cargo +1.100.1 fmt --all -- --check` | Passed |
| `bash scripts/check-ui-architecture.sh` | Passed (`UI architecture boundary: PASS`) |
| `cargo +1.100.1 build --release --locked -p db-pro-native` | Passed; optimized release build finished in 29.91s |
| `git diff --check` | Passed after source and evidence updates |
| `cargo +1.100.1 test -p db-pro-app connection::layout::tests -- --test-threads=1` (advanced-row update) | Passed, 3 tests |
| `cargo +1.100.1 check -p db-pro-app` (advanced-row update) | Passed |
| `cargo +1.100.1 fmt --all -- --check` (advanced-row update) | Passed |
| `bash scripts/check-ui-architecture.sh` (advanced-row update) | Passed (`UI architecture boundary: PASS`) |
| `cargo +1.100.1 build --release --locked -p db-pro-native` (advanced-row update) | Passed |
| `cargo +1.100.1 build --locked -p db-pro-native --features capture` (advanced-row update) | Passed |
| Advanced fixture, `DB_PRO_CAPTURE_TO=/tmp/connection-advanced-480-dark.png DB_PRO_WINDOW_SIZE=480x800 DB_PRO_CAPTURE_CONNECTION_ADVANCED=1 ./target/debug/db-pro-native` | Exit 0; screenshot shows initial dialog scroll position only, so SSL/SSH rows are not visually verified |

## Provider matrix

| Provider | Impact | Evidence | Status |
|---|---|---|---|
| PostgreSQL | None; layout only | N/A | Not affected |
| SQLite | None; layout only | N/A | Not affected |

## Runtime evidence

See `evidence/README.md` for PNGs, actual output dimensions and capture status.
The compact PostgreSQL and SQLite forms were inspected at 480×800 logical in
both themes. 1280×800 normal, loading and error states were inspected in both
themes. 1920 requests produced 1920×838 logical output in both themes. The 1440
dark request produced an inspectable 1440×838 frame but exited 1 because the
capture reply timed out; the 1440 light image was not produced. None of the
host-capped taller captures satisfy exact-size acceptance.
