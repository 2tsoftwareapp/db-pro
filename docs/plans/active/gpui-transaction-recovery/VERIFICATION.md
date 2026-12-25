# Verification — Transaction errors and disconnection handling

## Automated gates

- `cargo +nightly fmt --all -- --check` — clean.
- `cargo clippy --workspace --all-targets -- -D warnings` — clean.
- `cargo test --workspace` — 282 passed in `db-pro-infrastructure` alone, every
  other crate fully green. The one failure,
  `secret::keyring_vault::tests::delete_secret_reports_a_store_that_could_not_delete`,
  is a known pre-existing flake that only reproduces when the suite runs as
  root in this container; it is unrelated to this change (see project memory).
- `python3 tools/cc-scan.py . --fail-on error` — exit 0, no `erro`-level
  findings.
- `cargo check --release -p db-pro-gpui` — passes.

## Live PostgreSQL integration tests

`crates/infrastructure/tests/pg_transaction_recovery.rs`, run against a real
PostgreSQL 16 server (`--ignored`, `DATABASE_URL` + `PG*` env):

- a duplicate-key statement inside a manual transaction fails and the
  session enters `SessionTransaction::Failed`,
- `ROLLBACK` recovers a held session stuck on `25P02` ("current transaction
  is aborted") — this was a real bug this change fixes (see FINDINGS.md),
- `COMMIT`/further statements are refused while failed, matching PostgreSQL,
- `pg_terminate_backend` mid-statement is reported as `DB_CONNECTION_LOST` /
  `DB_CONNECTION_LOST_IN_FLIGHT` depending on timing,
- `reconnect` opens a fresh session.

All 6 tests pass.

## Runtime screenshots

Captured against a built `db-pro-gpui` debug binary, driven headlessly
(Xvfb + the deterministic `DB_PRO_CAPTURE_STATE`/`DB_PRO_CAPTURE_TO` capture
harness already used by earlier screens), seeded with a SQLite sample
database. Four new capture states were added for this screen
(`query_transaction_failed`, `query_rollback_review`,
`query_connection_lost`, `query_new_session`); each seeds the recovery state
directly (a failed ledger, or a `LostSession`) instead of needing a real
duplicate-key error or a dropped connection, so the shot is deterministic.

- [Failed transaction banner](screenshots/transaction-failed-banner.png) —
  danger banner, "Review rollback" button, `TX failed` tag, Commit disabled.
- [Rollback review dialog](screenshots/rollback-review-dialog.png) — opened
  from the banner; lists the one uncommitted write it discards, keeps the
  editor draft, "Roll back transaction" / "Cancel".
- [Connection lost banner](screenshots/connection-lost-banner.png) —
  "Outcome unknown", "Re-fetch row" / "Reconnect to new session" actions,
  status bar shows "Disconnected" in danger color.
- [New session banner](screenshots/new-session-banner.png) — after a
  successful reconnect: "New session · no statement from before the drop was
  replayed", only "Re-fetch row" left, status bar shows "New session".

**Limitation:** the capture harness has no deterministic theme toggle (no
`DB_PRO_THEME` env var), so each shot used whatever theme its fresh data
directory happened to render with — the failed-transaction and rollback
screenshots came out light, the two connection-lost screenshots came out
dark. All four confirm the new UI renders correctly; a full light+dark matrix
at multiple window sizes was not captured given this screen's time budget.
The banners, dialog and tags use the same GPUI Kit primitives (`Tag`,
`Button`, `banner_shell`) already verified in both themes on earlier screens,
so no new theme-specific styling risk is expected.

## Known limits (see FINDINGS.md for the full list)

- MySQL and Oracle stay `SessionTransaction::Unknown`; no runtime check
  against those drivers was done in this session.
- No automatic replay of the interrupted statement, ever — recovery is
  always reconnect-then-verify.
- Verification re-fetches the row with a plain `SELECT`; there is no
  side-by-side diff of what the draft meant to write versus what landed.
- Not checked at runtime: macOS, Windows, SQL Server, MySQL, Oracle, MongoDB.
