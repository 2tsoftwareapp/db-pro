Linux x86_64, official `libduckdb` v2.0.1 (archive checksum verified):

- `DB_PRO_DUCKDB_LIB=<libduckdb.so> cargo test --locked -p db-pro-infrastructure --lib duckdb`: 19/19 passed.
- Same command without the variable: 19/19 passed (library tests skip).
- `cargo clippy --locked -p db-pro-infrastructure -p db-pro-runtime --all-targets -- -D warnings`: clean.

Not run: in-app download, `make build`, workspace tests, macOS, Windows.
