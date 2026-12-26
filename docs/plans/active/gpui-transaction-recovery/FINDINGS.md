# Findings — Transaction errors and disconnection handling

## Bug found and fixed: ROLLBACK inside a held session skipped its own session setup

`PgLease::begin_scoped_run` ran a `pid` probe and set `search_path` before
every statement in a held (manual-transaction) session. After a statement
aborts the transaction (`25P02`), PostgreSQL refuses *any* further command on
that connection except `ROLLBACK`/`COMMIT` — including `SET search_path` and
the diagnostic probe. The fix (`begin_scoped_run(..., revocable)`) skips both
for a rollback-shaped statement in a held session.

**Proof:** with the skip disabled, both `pg_rollback_*` tests in
`pg_transaction_recovery.rs` failed with:
`ROLLBACK: query failed: current transaction is aborted, commands ignored
until end of transaction block`. With the fix, all 6 tests pass.

## Scope limits (tracked as non-goals, not defects)

- MySQL and Oracle manual transactions report `SessionTransaction::Unknown`
  after a failure; the UI shows the generic error only, no failed-tx banner,
  consistent with the project's existing script-safety-net for those drivers.
- `QUERY_TIMEOUT` is not treated as a lost session — the connection is known
  to still be there, just slow; retried statements use the same session.
- The existing per-row "outcome unknown" handling in the data grid
  (`table_data_edit`) is untouched; this feature is about the SQL editor
  surface only.
