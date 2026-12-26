# GPUI DDL Viewer

State: REVIEW
Branch: `claude/project-thread-nh8t1r`

## Goal
Screen 7 of 22 in the Stitch migration (project 12872578328774344113): read the definition of a table or
view, know where that text comes from, and follow its keys to related objects, without running anything.

## Baseline (`e029c8a`)
The DDL mode of a table tab was a plain highlighted text block. It did not say whether the SQL was stored
or rebuilt, could not be selected, and was built from the cached schema.

## Scope
1. Core: `RelationDdl { sql, source }` with `DdlSource::{Stored, Reconstructed}`; aligned column lines; the
   real primary key constraint name on PostgreSQL; user indexes in the DDL of a single SQLite table.
2. Viewer (`table_data_ddl_view.rs`, state in `table_ddl.rs`): back button, provenance tag and notice,
   read-only editor, Reload, Open in Query, Copy SQL, loading, error and refresh-error states.
3. Object Summary (`table_ddl_summary.rs`, `table_ddl_summary_view.rs`): provenance, primary key, foreign keys
   and referencing tables with cardinality, a button to the related DDL, Open in Schema ER, collapse.
4. Tab and status bar show that the tab is on DDL.

## Decisions
- Reconstructed DDL starts with a two-line comment that it is not the original source or a backup. The
  comment is part of what Copy SQL and Open in Query hand over.
- Reload reads the schema from the database, not the cache. Every open DDL is then rebuilt.
- Open in Query fills a new tab and never runs it.
- Escape goes back to the grid. Grid keys such as Delete no longer reach the hidden grid.
- When the DDL cannot be loaded, the old text is dropped so that it cannot be copied. When only the schema
  refresh fails, the old text stays, with an alert that says so.
- The existing Grid/Record/DDL/Profile/Structure switch stays above the toolbar from the design.
- Long lines wrap, as in the query editor.

## Non-goals
Editing DDL in place, and the server version shown in the design (no API provides it).

## Provider matrix

| Provider | Source | Runtime checked |
|---|---|---|
| PostgreSQL | reconstructed | yes, PostgreSQL 16 |
| SQLite | stored | yes |
| MySQL, SQL Server, Oracle | reconstructed | no |
