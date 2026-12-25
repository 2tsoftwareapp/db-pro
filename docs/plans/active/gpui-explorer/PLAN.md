# GPUI database explorer

State: REVIEW
Branch: `claude/project-thread-wby18p`, stacked on `claude/project-thread-o2de6e` (app shell, #666)

## Goal
Screen 2 of 22 in the Stitch migration (project 12872578328774344113, screen 03 and "Context menus"):
the schema tree of a connection, with the actions of every object type.

## Baseline (`e7b6408`)
Object groups mixed all schemas, sequences were not read, schema-wide indexes were not listed, and a
ten-icon toolbar sat above the tree. Drop and truncate only opened SQL in the editor.

## Scope
1. Tree: schema, object group, object, table members (`sidebar_model.rs`). New groups for sequences and
   schema-wide indexes. Tables, Views and Functions start open, the rest closed.
2. Header with new query, refresh, add and "More"; connection card; footer with Schema ER and Settings.
3. Context menus per object type (`sidebar_menu_model.rs`, dispatch in `sidebar_menu.rs`).
4. Confirmation dialog for empty, truncate and drop (`sidebar_destroy_model.rs`, `sidebar_destroy.rs`).
5. Keyboard: arrows, Enter, copy, refresh, F2 rename, Delete (`sidebar_nav.rs`).
6. Data: PostgreSQL sequences, index and view definitions, `LoadSchemaDdl`, SQL templates per object
   (`object_sql_templates.rs`, `schema_script.rs`).

## Decisions
- Menu labels follow Stitch, so some exceed the 14-character guideline in RULES §7.
- An action the engine or connection cannot do stays visible, disabled, with a short reason.
- New Table / View / Function and Edit Type open an SQL template; nothing runs before the user runs it.
- Only the confirmation dialog changes the database. It shows the exact SQL, refuses while a query,
  transaction or staged edit could conflict, and keeps the server's error on screen.
- The production write guard still applies to the dialog; it is not bypassed.
- Execute Function runs at once only when no argument is required.
- A schema refresh keeps the picked schema and forgets a cursor that is known only by position.

## Non-goals
Query editor, results and connection dialog, which have their own screens.

## Provider matrix
| Capability | PostgreSQL | SQLite |
|---|---|---|
| Sequences | listed; identity sequences cannot be dropped alone | none |
| Truncate, CASCADE | yes | no; the menu says "Empty / Drop…" |
| New Function, Drop Schema, Edit Type / Default | yes | disabled, "Not in SQLite" |
| Export Schema DDL | yes | yes |

MySQL, SQL Server and Oracle use the same generators, covered by unit tests only.
