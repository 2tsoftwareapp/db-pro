# Checklist — Transaction errors and disconnection handling

- [x] Domain: `SessionTransaction`, `ConnectionLost`/`ConnectionLostInFlight`,
      `savepoint_control`, `parse_write_target`.
- [x] Core: `registry::replace`, `connection_service::reconnect`.
- [x] Infrastructure: PostgreSQL rollback-in-held-session fix, lease loss
      tracking, SQLite `SessionTransaction` command, SQL Server/MySQL error
      mapping.
- [x] Runtime: `ConnectionApi::reconnect`, `QueryApi::session_transaction`,
      worker `Reconnect` command, `report_session_transaction` before a
      failed/cancelled run's terminal event.
- [x] Protocol/adapter: `UiCommand::Reconnect`, `UiEvent::{SessionTransaction,
      Reconnected, ReconnectFailed}`, translation both ways.
- [x] GPUI: `query_workbench::recovery` module — `TransactionLedger`,
      `LostSession`, run guards, toolbar (`Review rollback`, Commit
      disabled), rollback dialog, failed-tx banner, lost-session banner
      (Reconnect / Re-fetch row / Mark verified), status bar + title bar +
      tab pill, connection-close guard.
- [x] Unit tests: `transaction_control` (savepoints), `write_target`,
      `recovery::ledger`, `recovery` (classification, verify-target
      resolution, label).
- [x] `cargo +nightly fmt --all -- --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace` (all green except the pre-existing root-only
      `delete_secret_reports_a_store_that_could_not_delete` flake — not a
      regression, see `ci-speed`/project memory)
- [x] `python3 tools/cc-scan.py . --fail-on error`
- [x] `cargo check --release -p db-pro-gpui`
- [x] Live PostgreSQL: duplicate-key failure inside a manual transaction,
      rollback while aborted (`25P02`), `pg_terminate_backend` mid-statement
      (`crates/infrastructure/tests/pg_transaction_recovery.rs`, 6 tests).
- [x] Runtime screenshots of the failed-transaction banner, the rollback
      review dialog, the lost-connection banner and the post-reconnect
      "New session" banner (one theme each — see VERIFICATION.md).
- [ ] Open PR, ready for review, with assignee/reviewer and CI subscription.
