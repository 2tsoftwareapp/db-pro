# Verification

- `cargo test -p db-pro-runtime --lib profile` (4 passed)
- `cargo test -p db-pro-core -p db-pro-cli`
- clippy on core, runtime, cli with `-D warnings`
- CLI export, dry run, import and re-import with a SQLite connection.

Not collected: a server database, the OS keyring, `--resolve-env` end to end.
