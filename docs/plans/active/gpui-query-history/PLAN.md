# GPUI query history

State: REVIEW
Branch: `claude/project-thread-e5je6s`

## Goal
Screen 8 of 22 in the Stitch migration (project 12872578328774344113, screen 34): find a statement that
was run earlier, read all of it with its outcome, and take it back to an editor without running it.

## Baseline (`e029c8a`)
History was a drawer above the editor with a filter, Open, and a Run button that ran the SQL at once.
It mixed the user's statements with those of the agent, sample data and result paging. Cancelled runs
could be missing, and errors had no SQLSTATE.

## Scope
1. History tab (`query_workbench/history.rs`, `history/view.rs`): one tab per connection with search over
   SQL, outcome and error text, and a table of time, outcome and one-line SQL.
2. Details (`history/details.rs`): outcome, start time, duration, schema, source, error and highlighted
   full SQL, with Copy, Insert into editor and Open as new tab.
3. Data: each entry records its source and SQLSTATE (metadata migration v7). The list shows statements
   from the editor, data tools and saved tasks.
4. Cancel: the worker waits up to 2 s for the real outcome, so a stopped statement is recorded as
   cancelled, and one that finished first keeps its result.

## Decisions
- Nothing on this screen runs SQL. The one-click Run of the drawer is gone, as in the design.
- Insert goes after the statement at the cursor and selects the new text. It adds a missing separator.
- Run, format, save and editing shortcuts do nothing while the history is in front, because they would act
  on a hidden editor. Find goes to the history search.
- "Preview empty search" in the design is a demo control and is left out.
- Entries from before this version show the source "Not recorded" and stay in the list.
- `executed_at` is now the start of a run. It was the end.

## Non-goals
Deleting entries, a retention setting, paging beyond the latest 500 entries, and history across connections.

## Provider matrix

| Provider | History and details | Cancelled runs | SQLSTATE |
|---|---|---|---|
| PostgreSQL | yes | yes | yes, except constraint and permission errors |
| SQLite | yes | yes | not available from SQLite |
| MySQL, SQL Server, Oracle | shared code, not run | shared code, not run | no |
