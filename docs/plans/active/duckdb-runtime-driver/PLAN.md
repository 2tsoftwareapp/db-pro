# DuckDB driver downloaded at runtime

## Problem
`duckdb` with `bundled` compiles the whole C++ engine. Together with 12 parallel jobs the build
trips `systemd-oomd`, which kills the terminal.

## Approach
- Use the `loadable-extension` bindings, which do not link `libduckdb`.
- On the first DuckDB connection, download the pinned official build (v2.0.1), verify SHA-256,
  cache it under `<data dir>/drivers`, and fill the API table with `libloading`.
- `DB_PRO_DUCKDB_LIB` points at an installed library instead.

## Out of scope
Download progress UI; other drivers.
