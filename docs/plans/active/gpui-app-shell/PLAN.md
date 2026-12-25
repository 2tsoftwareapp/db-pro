# GPUI app shell

State: REVIEW
Branch: `claude/project-thread-o2de6e`

## Goal
Screen 1 of 22 in the Stitch migration (project 12872578328774344113, screens 03 and 23): one flat
frame around every workspace, with a vertical icon rail, a title bar and a status bar.

## Baseline (`379a7c6`)
Workspaces used rounded "islands", a two-row top bar, a centre toolbar, and separate "More tools" and
"New Session" menus. Several sections could only be reached through those menus.

## Scope
1. Title bar (`app/title_bar.rs`), shared by the welcome screen and workspaces: sidebar toggle, app
   menu, connection switcher, global search (Quick Open), theme toggle, Ask AI.
2. Rail (`app/activity_rail.rs`, model in `activity_rail_model.rs`): every section in three groups,
   with the ER diagram and Settings pinned at the bottom. History, saved queries and the diagram are
   surfaces of the query section (`query_workbench/shell_surface.rs`).
3. Status bar: connection or transaction state, database, schema, object counts, panel toggles.
4. Flat panes separated by 1px borders; shell sizes come from `crates/design-tokens` and follow zoom.
5. Labels in all five locales.

## Decisions
- The product name stays DB Pro.
- Ask AI replaces the Agent rail entry.
- MongoDB keeps only Query and Settings enabled; disabled entries explain why in a tooltip.
- Shortcuts are shown only where a real binding exists.

## Non-goals
The content of each section, which is migrated in its own branch.

## Provider matrix
Presentation only; no provider, protocol or SQL change. PostgreSQL, SQLite and MongoDB each have one
runtime check because the rail, connection chip and status bar depend on the driver.
