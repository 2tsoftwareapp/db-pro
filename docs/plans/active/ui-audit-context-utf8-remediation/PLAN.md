# UI audit context and UTF-8 remediation

State: RUNTIME_VERIFY. Source fixes, automated checks, live provider/runtime checks, and exact-size ER diagram captures are complete; app-to-runtime end-to-end and remaining confirmation/state captures are pending.

## Goal

Resolve the confirmed current-tree findings in the 2026-12-07 consolidated UI audit: provider-sensitive query preparation and metadata must follow the query document's connection; Agent context must not borrow another connection's schema catalog; SQL export dialect must match the result context; ER edge-label truncation must not panic on Unicode.

Baseline: `80b827ecdcdcbabf93783812e7d2f75fad45db7f`. The findings were first recorded against `7581f69989666dc2e524f06b21cb90bf03245351` in `docs/ui-audit/2026-12-07-consolidated-ui-audit/AGENT_EVIDENCE.md` §5.2.

## Scope

- P1: query parameter discovery, placeholder rewrite and row-limit rewrite use the target query connection's driver.
- P1: destructive confirmation labels identify the document-bound connection and schema.
- P1: ER foreign-key edge labels truncate on Unicode character boundaries.
- P2: query dialect/diagnostics and SQL export use document/result connection context.
- P2: Agent context uses document connection/schema and withholds the Explorer-only catalog when the connections differ.

## Out of scope

- The 155 inherited P2 source inventory; it was not revalidated in the latest audit.
- Layout-upgrade recommendations, which are code-only design directions rather than confirmed defects.
- The unverified EXPLAIN ANALYZE parameter watchlist and the unnamed AccessKit ScrollBar node; neither is a confirmed product defect.
- Provider behavior that cannot be established by available local evidence.

## Acceptance

- Every in-scope finding is traced through the current code and fixed at its responsible source.
- PostgreSQL and SQLite document bindings are handled independently; unknown driver context fails clearly rather than borrowing Explorer state.
- Regression coverage exercises opposite Explorer/document bindings and a multibyte ER label.
- Relevant build, formatting, UI architecture and runtime visual gates are recorded as actually run or explicitly pending.
- Lifecycle remains `RUNTIME_VERIFY` while required provider/UI evidence is incomplete.
