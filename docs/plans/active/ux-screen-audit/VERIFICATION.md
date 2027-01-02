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

# Performance baseline (Apple M1, release, 2027-01-02, single run)

`cargo test --release -p db-pro-gpui -- --ignored perf_ --nocapture --test-threads=1`

| Work | Size | Time |
|---|---|---|
| Explorer rows, unfiltered | 1k / 10k tables × 8 columns | 0.15 / 1.6 ms |
| Explorer rows, filtered | 1k / 10k tables | 1.0 / 10.1 ms |
| ER diagram layout | 1k / 10k tables, no foreign keys | 0.04 / 0.44 ms |
| Result sort, numeric column | 1k / 100k rows | 0.17 / 20 ms |
| Snapshot CSV import, on the UI thread | 10k / 100k rows × 4 columns | 4.6 / 45 ms |

Only the Rust work is timed: no element building, layout or paint, so this says nothing about frame
rate or about other database apps. Against an 8.3 ms (120 Hz) frame, the filtered explorer at 10k
tables and a 100k-row sort miss it; ER layout does not justify caching on these numbers.
