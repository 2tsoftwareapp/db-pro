# Screen 10 — Transaction errors and disconnection handling

**State:** RUNTIME_VERIFY
**Branch:** `claude/project-thread-3upz53`
**Goal:** Stitch screens 36–39. The app already has manual Commit/Rollback; this
adds the failed-transaction state, a "Review rollback" confirmation, and
handling for a connection lost mid-statement, with reconnect and row
verification.

## Baseline

Manual transactions (`BEGIN`/`COMMIT`/`ROLLBACK`) already worked
(`QueryTab::in_transaction`, `query_toolbar::render_transaction_actions`).
Missing: a distinct "failed" transaction state (PostgreSQL 25P02), a review
step before rollback, and any handling for a dropped connection — a lost
write before this change surfaced only as a generic error with no guidance.

## Scope

- Domain: `SessionTransaction` (NotOpen/Open/Failed/Unknown) read from the
  provider after a failed statement; `DbError::ConnectionLost` /
  `ConnectionLostInFlight`; `parse_write_target` to guess the one row a
  statement wrote, for re-fetching after reconnect.
- Runtime: `ConnectionApi::reconnect` (open a new session, swap the registry
  entry, close the old one); `QueryApi::session_transaction`; new
  `UiCommand::Reconnect` / `UiEvent::{SessionTransaction,Reconnected,
  ReconnectFailed}`.
- GPUI: a per-tab `TransactionLedger` (statements since `BEGIN`, savepoints,
  what a `ROLLBACK` would discard); a connection-wide `LostSession` state
  machine (dropped → reconnect → verify); banners, a rollback review dialog,
  toolbar/status-bar/title-bar wiring, run guards.

## Decisions

- A lost session is connection-wide, not per tab: `Reconnect` replaces the
  one handle every tab's `session_id` is pinned to (`registry::replace`).
- Never auto-replay a statement after reconnecting. The user re-fetches the
  row or marks the outcome verified by hand.
- Verification re-fetches the specific row with a plain `SELECT` using the
  table's primary key, parsed from the statement text — not a dedicated
  "verification pane" with a column diff. This keeps the surface smaller and
  reuses the existing table preview, which already shows current server
  values.
- `TRANSACTION_FINAL_OUTCOME_UNKNOWN` (a commit whose acknowledgement never
  arrived) is treated as the same "in flight" lost-session case as the
  runtime's own `DB_CONNECTION_LOST_IN_FLIGHT` code.

## Non-goals

- MySQL and Oracle report `SessionTransaction::Unknown` (no cheap probe);
  their manual-transaction UX is unchanged by this feature.
- No automatic replay of the interrupted statement, ever.
- No side-by-side "server vs local" diff table (see Decisions).

## Provider matrix

| Provider   | Failed-tx probe (25P02) | Connection-lost detection | Reconnect |
|------------|--------------------------|----------------------------|-----------|
| PostgreSQL | `SELECT 1` probe, 2s     | yes                         | yes       |
| SQLite     | actor command            | n/a (local file)            | yes       |
| SQL Server | `XACT_STATE()` probe     | yes                         | yes       |
| MySQL      | Unknown (not probed)     | yes (query/execute paths)   | yes       |
| Oracle     | Unknown                  | not wired                   | yes       |
| MongoDB    | n/a (no manual tx UI)    | n/a                         | n/a       |
