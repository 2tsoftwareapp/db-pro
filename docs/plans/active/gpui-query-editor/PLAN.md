# GPUI query editor

State: REVIEW
Branch: `claude/project-thread-alycag`

## Goal
Screen 3 of 22 in the Stitch migration (project 12872578328774344113, screens 04, 05, 06, 07 and 23):
write a script, run or explain any statement from inside the editor, and act on results and errors
without leaving the screen.

## Baseline (`e7b6408`)
The editor and results sat in rounded cards. A script reported nothing until it finished, a failed
statement showed one line of text without SQLSTATE or hint, and the plan replaced the editor.

## Scope
1. Statement controls in the editor (`statement_sections.rs`, `statement_lens.rs`): a frame around the
   current statement, and Run, Stop, Retry, Logic, state and duration on each statement.
2. Toolbar (`query_toolbar.rs`): Run All, Run Current, Stop, Explain, Format, schema, limit, run status.
3. Output pane (`output_panel.rs`): one tab per result, then Explain Plan, Messages and Errors.
4. Result grid and pager (`results_view.rs`, `result_pager.rs`): typed headers, pages over loaded rows,
   and the next page fetched from the server.
5. Failures (`query_failure.rs`, core `sql_error_fix.rs`): SQLSTATE, position, server hint, Apply Fix
   for a misspelled name, and Ask AI to Fix.
6. Backend: a `StatementStarted` event per statement, and SQLSTATE and hint kept from PostgreSQL.

## Decisions
- Apply Fix edits the text and never runs it. It is offered only while the text is the one that failed.
- Ask AI to Fix and Logic put a prompt in the Agent panel and do not send it.
- A server hint is labelled HINT; DB Pro's own closest-name guess is labelled SUGGESTION.
- After a failed write batch, earlier statements show no "done" state because they were rolled back.
- SQLite plans show no cost, because SQLite reports none.

## Non-goals
Row inspector redesign and "Open Data Grid" (screen 4), colored pills for enum values, server version,
sub-millisecond timings, server NOTICE messages, and SQLSTATE for constraint and permission errors.

## Provider matrix

| Provider | Progress per statement | SQLSTATE and hint | Name fix | Explain |
|---|---|---|---|---|
| PostgreSQL | yes | yes | server hint, else closest name | cost, rows, warnings |
| SQLite | yes | not available from SQLite | closest name | query plan without cost |
| MySQL, SQL Server | implemented, not run | no | closest name, not run | not run |
| Oracle | read-only scripts, not run; write scripts are not supported | no | closest name, not run | not run |
