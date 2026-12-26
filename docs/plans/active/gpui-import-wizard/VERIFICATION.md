# Verification: Import wizard (screen 12)

## Automated gates (all run in this session, on this branch)

```bash
cargo +nightly fmt --all -- --check          # clean
cargo clippy --workspace --all-targets -- -D warnings   # clean
cargo test --workspace                       # 436 gpui-app tests passed, 0 failed
cargo check --release -p db-pro-gpui         # clean
python3 tools/cc-scan.py . --fail-on error   # exit 0, only warnings
```

`cargo test -p db-pro-gpui data_tools` specifically: 25 passed, including the 7 new
`plan.rs` tests for mapping/validation (`mapping_auto_matches_by_case_insensitive_name`,
`mapping_status_flags_type_mismatch`, `mapping_status_flags_empty_value_into_not_null_column`,
`mapping_status_allows_empty_value_into_nullable_column`,
`mapping_status_is_ignored_without_a_toggle`, `project_mapped_rows_drops_ignored_columns`,
`validate_widths_rejects_ragged_rows`).

`style_guard_tests::literal_sizes_do_not_grow` and `::colors_come_from_the_theme`
both pass — the wizard's fixed widths/heights are design tokens, not literal `px(...)`.

## Runtime verification (manual, Xvfb + xdotool, SQLite)

Built and ran the real `db-pro-gpui` debug binary headlessly
(`Xvfb :77`, 1440x900, `mesa-vulkan-drivers`/lavapipe), connected to a fresh
`/tmp/import-demo/sample.db` with an `orders` table
(`id INTEGER PRIMARY KEY, customer_id INTEGER NOT NULL, status TEXT NOT NULL DEFAULT 'pending', total_cents INTEGER NOT NULL, note TEXT`),
and drove the wizard end to end:

1. **Source File** — typed target `main.orders`, a 3-line CSV (header + 2 rows, one
   row carrying a `$42.00` value in `total_cents` to exercise the type-mismatch
   path). `screenshots/dark-1440x900-01-source.png`
2. Clicked **Next: Map Columns** → **Mapping & Validation** — 4 of 5 columns
   auto-matched and `MAPPED`, `extra_col` auto-`IGNORED` (no match), summary line
   "4 mapped · 1 ignored · 0 errors blocking". `screenshots/dark-1440x900-02-mapping.png`
3. Clicked **Next: Review & Run** → **Review & Run** — shows
   `Target: main.orders on /tmp/import-demo/sample.db · Local · 2 rows ready` and the
   exact generated `INSERT` script (2 statements). `screenshots/dark-1440x900-03-review.png`
4. Clicked **Apply import…** — the existing reviewed-write confirmation card appears
   with the same SQL and a `Run write` / `Cancel` pair.
   `screenshots/dark-1440x900-04-write-confirm.png`
5. Clicked **Run write** — "Data write completed · 2 row(s) written in 6 ms" toast and
   banner; the wizard reset itself back to Step 1 (`invalidate_import_parse`).
   `screenshots/dark-1440x900-05-write-completed.png`
6. Confirmed the write actually landed:
   `sqlite3 /tmp/import-demo/sample.db "select * from orders;"` →
   `1|10|active|1500|` and `2|11|pending|$42.00|` — both rows present, including the
   `$42.00` text value (SQLite's dynamic typing accepted it verbatim; see FINDINGS.md).
7. Toggled light theme and re-captured the Source step
   (`screenshots/light-1440x900-06-source.png`) and a ragged/duplicated-CSV
   validation-error state — "row 1 has 9 cells, expected 5" — showing the
   `validate_widths` guard rejecting malformed input before it reaches mapping
   (`screenshots/light-1440x900-07-validation-error.png`).

Not exercised at runtime: PostgreSQL/MySQL/SQL Server/Oracle targets (only SQLite),
macOS/Windows, and the 1280x800 / 1920x1080 sizes (scoped down like prior screens,
1440x900 dark+light only).

## Known limits (see FINDINGS.md for detail)

- CSV only, no XLSX/multi-worksheet.
- Single reviewed `RunQueryMulti` script, capped at `MAX_WRITE_ROWS` rows — no
  batch/COPY streaming, no progress bar, no pause/cancel, no per-row retry.
- Column remapping to a *different* target column isn't supported, only
  Include/Ignore on the auto-match; to remap, edit the CSV header.
- Type/null validation is based on each column's first data row only, not a full
  scan (matches the panel's existing single-script write model).
- No new `capture.rs` deterministic states were added for this screen; screenshots
  were captured by hand-driving the running binary.
