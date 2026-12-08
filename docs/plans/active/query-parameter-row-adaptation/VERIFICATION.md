# Verification

Focused checks passed after the layout changes. Exact viewport runtime gates are
still pending where the host capture driver capped the requested height.

## Commands

| Command | Result |
|---|---|
| `cargo +1.100.1 test -p db-pro-app query_parameters_view -- --test-threads=1` | Passed, 3 tests |
| `cargo +1.100.1 test -p db-pro-app query_layout_surface_view -- --test-threads=1` | Passed, 7 tests |
| `cargo +1.100.1 check -p db-pro-app` | Passed |
| `cargo +1.100.1 build --locked -p db-pro-native --features capture` | Passed after the fixture and layout edits |
| `cargo +1.100.1 fmt --all -- --check` | Passed |
| `bash scripts/check-ui-architecture.sh` | Passed (`UI architecture boundary: PASS`) |
| `cargo +1.100.1 build --release --locked -p db-pro-native` | Passed; finished optimized release build in 37.43s |
| `git diff --check` | Passed for the staged implementation after evidence docs were updated |

## Runtime evidence

Captured from the native app with the deterministic query-parameter fixture.
Both themes show the parameter heading, label, input and secret checkbox fully
above the status bar at logical 1280×800. The 1920-wide captures show the same
controls at logical 1920×838; the host driver produced 3840×1676 pixels (2×
scale), capping height despite requesting 1080. No exact 1440×900 capture is
available yet. PNGs and capture dimensions are in `evidence/`.

## Provider matrix

| Provider | Impact | Evidence | Status |
|---|---|---|---|
| PostgreSQL | None; layout-only | N/A | Not affected |
| SQLite | None; layout-only | N/A | Not affected |
