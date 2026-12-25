# Findings: Import wizard (screen 12)

## Architecture fit

- The panel already had a one-shot "load CSV → preview → build INSERT → confirm →
  run" path (`ImportPreview`, `preview_import`, `prepare_apply_import` in the old
  `actions.rs`/`transfer_view.rs`). It had no column mapping or per-column
  validation; it just required the CSV header to already match target columns
  exactly. This PR replaces it with the 3-step wizard and removes the old code
  paths it superseded.
- `table_details` (schema lookup) had to become `pub(super)` so the new
  `import_wizard` submodule could reuse it instead of re-querying the live schema
  cache a second way.
- Mapping/validation logic was pulled into `plan.rs` (no GPUI types) so it is
  testable without a window — matches how `parse_csv`/`build_import_insert_sql`
  were already structured there.

## Type/null validation is sample-based, not full-scan

`mapping_status` checks each mapped column's *first data row* value against the
target column's declared type and nullability. It does not scan every row. A
column can show `MAPPED` in the wizard and still hit a runtime type/constraint
error on a later row, exactly like every other write in this panel (there is no
per-row pre-flight; the generated SQL is reviewed once and run once). This is a
deliberate consequence of the CSV-only / single-script scope decision, not an
oversight — worth calling out to reviewers since it's easy to assume "no errors
shown" means "every row is guaranteed to insert cleanly."

## SQLite's dynamic typing hides the type-mismatch path well

While driving the UI by hand, a `total_cents` value of `$42.00` against an
`INTEGER` column still shows `MAPPED` in some runs because SQLite's type
affinity will accept and store the text value (confirmed via `sqlite3 ... select *`:
the row that had `$42.00,note2` as a raw literal landed verbatim). The
`type_mismatch` heuristic in `plan.rs` does flag this value for an `int`/numeric
target in its unit tests (`mapping_status_flags_type_mismatch`), so the gate
works; it's only the hand-driven runtime demo against SQLite specifically that
can look deceptively "clean" because the write still succeeds. Don't use this
as evidence the heuristic is broken — the unit test is the source of truth.

## No capture-harness states added

Earlier screens added deterministic `DB_PRO_CAPTURE_STATE` variants in
`app/capture.rs` for their own screenshots. This screen's runtime verification
was done by hand-driving the real binary under Xvfb + xdotool instead, to save
time. This means there is no repeatable one-command way to reproduce these
exact screenshots later — a follow-up could add
`ImportSource` / `ImportMapping` / `ImportReview` capture states the same way
`er_diagram_inspector` etc. were added for screen 11.
