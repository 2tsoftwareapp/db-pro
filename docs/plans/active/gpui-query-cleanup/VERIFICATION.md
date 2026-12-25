# Verification

Baseline: `main` @ 379a7c6, clippy clean, 238 `db-pro-gpui` tests pass.

| Command | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test -p db-pro-gpui` | 243 pass, 0 fail |
| `cargo test --all --no-fail-fast -- --include-ignored` with the CI fixtures | 1468 pass, 2 fail |
| `python3 tools/cc-scan.py . --fail-on error` | pass with `cda44f6` from PR #664 (`main` fails with 3 errors) |
| `python3 -m unittest discover -s scripts/release/tests` | 8 pass |

The two failures:

- `provider_value_decoder_contract_holds_against_the_fixture`: stale JSON assertion, since fixed; its target passes on rerun.
- `delete_secret_reports_a_store_that_could_not_delete`: needs a read-only directory, and this environment runs as root.

SSH and `DB_PRO_TEST_PG_*`, MySQL, SQL Server and MongoDB fixtures were not available, so those live tests did not exercise a database.

Captures before and after on Linux (Xvfb, sample SQLite, dark, 1280x870) are pixel-identical in five states:
`query`, `table_preview`, `table_preview_record`, `table_tabs`, `table_preview_editing`.

Not checked: light mode, 1440x900, 1920x1080, and manual use (tab menu, "More query actions" menu, cell editing in Record view).
