# Plan: Import wizard (screen 12)

Build the Import screen from the Stitch design (screens 17-20: Mapping & Validation,
Running, Source File & Format, Complete with Partial Failures) inside the existing
`crates/gpui-app/src/data_tools` panel, reusing the app's single-script write
architecture instead of adding new streaming/batch infrastructure.

## Scope decision

The Stitch mockups show a general-purpose importer: XLSX with a worksheet picker,
batched/streamed writes with a progress bar, pause/cancel, and a per-row retry
dead-letter queue for partial failures. None of that exists in the runtime/protocol
layer today — every write in this panel (seed INSERT, bulk edit, AI fill) goes out as
one `UiCommand::RunQueryMulti` script that the user reviews before running, capped at
`MAX_WRITE_ROWS`.

Rather than build new streaming infrastructure for this one screen, this PR follows
the established pattern (see screen 9 Export's SQLite single-connection limit, screen
10's rollback-only-matches-primary-key note) and ships a reduced but fully working
3-step wizard:

1. **Source File** — paste or load a CSV, mark whether the first row is a header.
2. **Mapping & Validation** — auto-match source columns to target columns by
   case-insensitive name, Include/Ignore each column, see per-column status
   (Mapped / Ignored / Type error / Null error).
3. **Review & Run** — see the exact generated `INSERT` script, then run it through
   the existing reviewed-write confirmation flow.

Dropped from the mockups, as documented limits: XLSX/multi-worksheet import,
batch/COPY streaming with progress, pause/cancel, per-row retry, and remapping a
column to a different target column (only Include/Ignore on the auto-match is
supported — to remap, edit the CSV header).

## Implementation

- `data_tools/plan.rs`: pure mapping/validation logic (`MappingEntry`,
  `MappingStatus`, `build_mapping`, `mapping_status`, `type_mismatch`,
  `project_mapped_rows`), fully unit tested.
- `data_tools/import_wizard.rs`: the 3-step UI, using the `gpui-component` `Stepper`,
  built on the existing `table_details`/`PendingWrite`/write-confirmation plumbing.
- Shared `sql_preview_box` helper (`data_tools/view.rs`) deduplicates the
  "review before running" SQL box across seed/write/import panels.
- New design tokens for the wizard's fixed widths/heights (`design-tokens` crate +
  `app/tokens.rs` wrappers) to stay under the `style_guard_tests` literal-`px` budget.

See `FINDINGS.md` for what was learned while building this and `VERIFICATION.md` for
how it was tested.
