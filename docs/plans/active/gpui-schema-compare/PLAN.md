# Schema Compare (screen 14) — Plan

State: COMPLETED
Branch: `feature/gpui-schema-compare`

## Goal

Build the Stitch "Schema Compare" screen (screens 42-45 of the Stitch export)
on top of the existing snapshot-vs-live-schema comparison feature: let the
user scope which categories of schema object are compared, review a unified,
filterable diff table that is honest about categories excluded from the
comparison, inspect a single object's attribute-level differences, and export
a Markdown/JSON report of the diff.

## Evidence / baseline

- Current implementation (pre-change): `schema_compare.rs` only compared
  tables/columns, views (matched by identity only, no definition diff),
  and routines (matched by identity only, no body diff). Diffs were plain
  `removed: Vec<String>` / `added: Vec<String>` / `changed: Vec<String>`
  string lists with no attribute detail and no notion of "not compared".
- `db_pro_protocol::runtime_schema_types::UiSchemaSummary` already carries
  `indexes`, `table_details[].foreign_keys`, `views[].definition`,
  `triggers`, and `functions[].definition/volatility/...` — enough to do
  real per-category diffing without any protocol or backend change.
- Existing tests: none for schema_compare's diff logic before this change
  (only smoke-level panel tests, if any).

## Scope

- Comparison-scope toggles for Constraints & FKs / Views / Indexes /
  Triggers & Functions (Tables & Columns is always compared).
- Unified `ObjectDiff` model across all categories with a `DiffState` that
  includes `Unknown` for objects in an excluded category (never silently
  reported as Matched or Absent).
- Filterable diff table (by state and by free-text object name) driven from
  the Stitch "Review schema differences" screen.
- Per-object detail panel (attribute-level baseline/candidate rows) driven
  from Stitch's object detail screen.
- Markdown/JSON schema-diff report export (copy to clipboard, save to file),
  matching the Stitch "Preview Local Schema Report" screen.

## Non-goals

- Full two-independent-connection baseline/candidate picker as shown in the
  Stitch mockup (choosing two separate saved connections/environments to
  diff). The existing architecture compares a saved snapshot against the
  live schema of the *same* connection; this change only adds category
  scoping on top of that model. Flagged as a known limitation below.
- Any change to `migration_to()`/migration planning behavior — it still only
  considers tables/columns, unaffected by the new scope toggles.

## Provider matrix

| Provider | Supported | Required proof |
|---|---|---|
| PostgreSQL | yes (via existing `UiSchemaSummary` introspection) | unit tests on protocol-level fixtures; not driven live in this change |
| SQLite | yes | unit tests on protocol-level fixtures; runtime screenshot driven against the seeded sample SQLite DB |

## Architecture

`SchemaSnapshot::compare(&self, current: &UiSchemaSummary, scope: CompareScope) -> SchemaComparison`
builds a `Vec<ObjectDiff>` from table/column pairs (always) plus
view/index/foreign-key/trigger/function pairs gated by `CompareScope`
booleans. Each category uses the shared generic `build_object_diff<T>` helper
over `BTreeMap`-keyed object identities, short-circuiting to
`DiffState::Unknown` when its category is excluded from scope. The panel
(`SchemaComparePanel` in `schema_compare.rs`) owns `scope`, `diff_filter`,
`object_filter` (text), and `selected_object` (row index) as local state;
`set_scope` recomputes the comparison from the already-fetched snapshot/live
schema with no new backend request. `report.rs` renders `ObjectDiff` slices
into Markdown or JSON, reusing the `audit_export.rs` atomic-file-write
pattern for "Save report...".

## Acceptance criteria

- [x] Category scope toggles update the diff table without re-fetching schema
- [x] Every object in an excluded category reports `Unknown`, not Matched/Absent
- [x] Diff table supports state filter chips + free-text filter
- [x] Selecting a row shows an attribute-level detail panel
- [x] Markdown and JSON report export (copy + save to file)
- [x] Unit tests cover table/column/FK/index/view/trigger/function diffing and report generation
- [x] `cargo +nightly fmt`, `clippy -D warnings`, `cc-scan --fail-on error`, full test suite all pass
