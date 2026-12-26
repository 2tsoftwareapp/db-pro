# GPUI ER diagram enhancements findings

## P0
None.

## P1
None known.

## P2
- SQLite has no named foreign-key constraints; the constraint name shown in the Relationships list and
  the inspector (`<table>_fk_<id>`) is synthesized by the introspection layer, not read from the database.
- Cardinality is a heuristic (source columns == source table's primary key => `1 : 1`, else `N : 1`). A
  foreign key over a `UNIQUE` (non-primary-key) column reads as `N : 1` even though it is effectively
  one-to-one, because the protocol's `UiSchemaColumn` does not carry a `is_unique` flag the way the core
  domain's `Column` does.
- The structured list and inspector only cover the diagram's current scope (focused table plus up to 4
  neighbors, capped at 6 edges) — the same cap the canvas already applies. A table with more than 4
  foreign-key neighbors needs to be re-focused to see the rest, rather than scrolling one long list.
- MySQL, SQL Server and Oracle were not exercised at runtime for this change; their `on_update` /
  `on_delete` plumbing compiles and is covered by existing introspection code, but not re-verified here.

## Fixed during this change
- `ON UPDATE` / `ON DELETE` existed in the core domain model and every provider's introspection but were
  silently dropped by `ForeignKeySummary` (runtime) and `UiSchemaForeignKey` (protocol) before reaching the
  UI, so no screen could ever have shown them.
