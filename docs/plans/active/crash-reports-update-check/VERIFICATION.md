# Verification

- `cargo test -p db-pro-runtime --lib -- crash update_check` (4 passed)
- `cargo test -p db-pro-gpui -p db-pro-core`
- clippy on core, runtime, gpui, cli, infrastructure with `-D warnings`
- Settings > General captured in dark and light at 1280x800.

Not collected: other window sizes, the crash and update notices, a live update response.
