# Verification

- `cargo +nightly fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `cargo test --workspace`: 2062 passed, 0 failed
- `tools/cc-scan.py` on changed files, `--fail-on error`: pass (3 warnings)
- Runtime, SQLite sample: a scheduled task with `:customer = 1` succeeded with 2 rows, matching a
  direct count; the same task with no value failed and named `:customer`.
- Task editor captured at 1280x800, dark and light.

Not run: PostgreSQL/MySQL runtime, 1440x900 and 1920x1080 captures, and interactive
reopening of a saved query (covered by store tests only).
