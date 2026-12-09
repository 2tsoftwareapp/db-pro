# Findings

Baseline source SHA: `80b827ecdcdcbabf93783812e7d2f75fad45db7f`. Audit evidence SHA: `7581f69989666dc2e524f06b21cb90bf03245351`.

## Confirmed at audit SHA; rechecked at baseline HEAD

- **P1 — Query preparation uses Explorer driver.** `events_query_dispatch.rs` passes `active_driver()` into row-limit rewriting and `query_execution_context`; `query_execution_actions.rs` uses that driver for parameter discovery and placeholder rewriting. A query document bound to SQLite can therefore be parsed as PostgreSQL while Explorer selects PostgreSQL. The inverse mismatch is also possible.
- **P1 — Destructive confirmation can name the wrong connection/schema.** `hold_destructive_run_bound` uses `active_connection_name()` and `active_schema()` although query dispatch resolves the target through the active document's connection first.
- **P1 — ER edge-label truncation can panic.** `diagram_view.rs` slices a database-derived label at byte offset 34 after checking byte length; a multibyte boundary can panic during paint.
- **P2 — Agent context can mix connections.** `build_agent_run_inputs` uses the document connection ID but falls back to global schema and always supplies the single Explorer catalog.
- **P2 — Query diagnostics and editor dialect use Explorer driver.** The diagnostic refresh paths and `editor_dialect()` read `active_driver()`.
- **P2 — SQL export dialect uses Explorer driver.** Export format support and SQL generation read `active_driver()` rather than preserving the document/result context.

## Explicitly not promoted to confirmed findings

- EXPLAIN ANALYZE prepared parameters through a destructive confirmation: provider reachability was not established.
- Unnamed ScrollBar semantic node: audit rule fired, but end-user defect versus framework node was not triaged.
- The later layout audit lists recommendations without runtime evidence and does not claim a new P0/P1 defect.
