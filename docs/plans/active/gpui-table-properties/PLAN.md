# GPUI table properties

State: REVIEW
Branch: `claude/project-thread-p8rpvs`

## Goal
Screen 6 of 22 in the Stitch migration (project 12872578328774344113, screens 10 to 16): the Properties
tab of a table, with columns, constraints, foreign keys, indexes, triggers, statistics and permissions.

## Baseline (`e029c8a`)
The table tab had a read-only "Structure" view that listed columns, indexes and foreign keys. Nothing
could be edited there, and statistics, triggers, privileges and policies were not shown.

## Scope
1. Read: a `TablePropertiesReader` port with a PostgreSQL catalog reader. Other engines use the existing
   schema introspection (`table_design/introspected.rs`).
2. Plan: `application/table_design/` turns typed changes into quoted SQL, in an order that applies.
3. Run: `LoadTableProperties` and `ApplyTableDesign` through protocol, runtime and ui-adapter.
4. UI: `query_workbench/table_properties/`. Seven sections, a filter, a summary strip, an inspector form,
   staging, Preview SQL, Review & Apply, Run ANALYZE, Ask AI and Open in ER.
5. `TablePreviewMode::Structure` became `Properties`; the old structure view is removed.

## Decisions
- Every section stages its edits. Designs 10 to 12 apply column, constraint and key edits at once; one
  rule for all seven sections is easier to predict, and one script covers dependent changes.
- Drops run first. Everything that can runs in one transaction. `CREATE / DROP INDEX CONCURRENTLY` cannot,
  so it runs last, and the dialog says so. If it fails, the message counts the applied statements and the
  table is read again. No atomicity is claimed across the two parts.
- A failed transaction keeps the staged edits and shows the server's error.
- Staged edits keep the table open: leaving or closing the tab is refused with a reason. For the same
  reason the dialog offers "Copy SQL" where the design has "Open in Editor".
- A changed form must be staged or reset before another row or section is picked.
- Grid shortcuts are off while Properties is shown, because the grid is hidden.
- Labels describe what is measured: "Index scans", not the design's "Hit rate". "Validated" comes from
  the catalog flag.
- What an engine cannot do stays visible, disabled, with the reason.
- The production write guard still applies.

## Non-goals
Grid, record, DDL and profile tabs; column-level privileges; creating or renaming tables; an unlock
control for production connections.

## Provider matrix
| Capability | PostgreSQL | SQLite |
|---|---|---|
| Columns | add, edit, drop, identity, comment | add, rename, drop |
| Constraints and foreign keys | add, edit, validate, drop | read-only; SQLite has no ALTER for them |
| Indexes | add, edit, drop, concurrently | add, edit, drop |
| Triggers | add, edit, enable, drop | add, edit, drop |
| Statistics | `pg_stats`, sizes, ANALYZE | row estimate, ANALYZE |
| Privileges, row-level security | yes | none; the section says so |

MySQL, SQL Server and Oracle are read-only here, with the reason shown. They are not checked at runtime.
