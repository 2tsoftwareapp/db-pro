# Verification

Ran on macOS:

- `cargo test -p db-pro-infrastructure --lib meta::` (21 passed)
- `cargo clippy -p db-pro-infrastructure -p db-pro-runtime -p db-pro-gpui -p db-pro-cli --all-targets -- -D warnings`
- CLI against a damaged `meta.db` in a temporary data directory: refused with the damage message.

Not collected: the desktop restore dialog was not opened; no Windows or Linux run.
