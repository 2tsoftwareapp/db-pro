# Verification

Baseline before changes (main, e7f973ec): build ok, gpui-app and design-tokens tests passed (230), clippy -D warnings clean.

After changes (uncommitted):
- `cargo +nightly fmt --all -- --check`, `cargo check --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --workspace`: 1354 passed, 0 failed, 105 ignored.
- One parity assertion changed: input radius is now smaller than card radius (was equal).
- Capture with a temporary `DB_PRO_DATA_DIR`: `query`, `table_preview`, `query_sidebar_empty`,
  dark and light, three sizes. Five of the images were inspected. No empty, loading or error
  panel was visually verified.
