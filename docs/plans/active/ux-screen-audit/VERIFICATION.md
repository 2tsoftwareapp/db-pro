# Data correctness

- `cargo +nightly fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `cargo test -p db-pro-gpui`: 701 + 6 + 7 passed
- Not run: `cargo test --workspace`, release build.
- Runtime: none of the five fixes was exercised in the running app or against PostgreSQL. The added
  tests cover the decision functions, not the event wiring or the buttons.

# Shared panel frame (Security, Database objects, Server administration)

- fmt, workspace clippy `-D warnings`, `cargo test -p db-pro-gpui`: pass
- Runtime: captured the three screens on the SQLite sample, dark and light, 1280×800: header, inset and
  the single unsupported state line up.
- Not verified: the PostgreSQL (supported) state, feedback/confirmation states, 1440×900, 1920×1080.
- `DB_PRO_CAPTURE_STATE` gained `security`, `objects`, `server` for this.
