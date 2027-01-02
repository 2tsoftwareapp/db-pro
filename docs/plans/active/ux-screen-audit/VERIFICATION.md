# Data correctness

- `cargo +nightly fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `cargo test -p db-pro-gpui`: 701 + 6 + 7 passed
- Not run: `cargo test --workspace`, release build.
- Runtime: none of the five fixes was exercised in the running app or against PostgreSQL. The added
  tests cover the decision functions, not the event wiring or the buttons.
