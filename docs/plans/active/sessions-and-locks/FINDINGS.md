# Findings — Sessions and Locks

## Confirmed working end to end against live PostgreSQL

Driven by hand (Xvfb + xdotool, `db-pro-gpui` built from this branch) against
PostgreSQL 16, with a real blocking scenario:

- Session A: `BEGIN; LOCK TABLE orders IN ACCESS EXCLUSIVE MODE; SELECT
  pg_sleep(600);`
- Session B: `ALTER TABLE orders ADD COLUMN archived_at timestamptz;` (queues
  behind A).

Observed in the running app:
- The segmented state filter showed live counts (`All · 7`, `Active · 2`,
  `Idle in transaction · 0`, `Waiting on lock · 3`) and reclassified sessions
  correctly as more backends queued up behind the same lock (Database
  Explorer's own schema-introspection queries also piled up on the locked
  table — see below).
- Each blocked session row showed a red "blocked" tag and "waiting on PID
  5335".
- The "Blocking chains" group box rendered one line per waiting lock, e.g.
  `PID 5348 (postgres · active) waiting AccessExclusiveLock on orders →
  blocked by PID 5335`.
- Terminate preflight on the blocker (PID 5335) showed: signal name
  (`SIGTERM`), the exact statement (`SELECT pg_terminate_backend(5335);`),
  backend metadata, and the warning `Terminate session will release locks
  waited on by 3 other session(s): PID 5348, 9824, 9826.`
- Cancel preflight on a waiter (PID 5348) showed the info line `Backend 5348
  is itself waiting on PID 5335 (postgres · active).`

## Real bug found: a lock wait on any table stalls the whole monitoring snapshot

`MonitoringService::snapshot` (`crates/core/src/application/
monitoring_snapshot.rs`) loads `sessions`, then `locks`, then
`relation_sizes` sequentially, and only emits `MonitoringSnapshotLoaded` once
*all three* complete. `relation_sizes` (`crates/infrastructure/src/postgres/
monitoring.rs`) runs a single statement that calls `pg_total_relation_size()`
for every table in the database, which takes `AccessShareLock` on each one in
turn.

When any table is blocked behind a queued conflicting lock request (exactly
the "ALTER TABLE queued behind nothing, another session queued behind it"
scenario this screen exists to diagnose), PostgreSQL's lock-queue fairness
policy makes the `relation_sizes` query's `AccessShareLock` request queue
behind the pending exclusive request too — even though `AccessShareLock`
would otherwise be compatible with every currently-*granted* lock. The
snapshot query reproduced this directly during manual testing: it sat for
over two minutes (bounded only by the connector's own `query_timeout`,
confirmed via `pg_stat_activity` showing the relation-size backend itself
`wait_event = relation`) before the existing per-backend timeout finally
tripped and the service fell back to an empty relation-size list (the error
path already in place in `monitoring_snapshot.rs` renders without size data).

Net effect: the one screen meant to show an operator what is blocked and let
them cancel/terminate it is itself unusable for that whole wait — in this
repro, for however long the connector's query timeout allows (potentially
much longer than that in a real incident with a long `query_timeout`
configured, since nothing here failed fast on purpose).

- Severity: P1, "major user flow broken" per `AGENTS.md` — the broken flow is
  this exact feature.
- Not fixed in this PR: it is a pre-existing condition in
  `relation_sizes`/`monitoring_snapshot`, not something the filter/chain/
  preflight UI work introduced, and a proper fix (e.g. a short `lock_timeout`
  scoped to just that one query, with the existing graceful-degrade path
  already in place to catch it) touches the PostgreSQL connector/port layer,
  outside this screen's UI-only scope.
- Recommendation for a follow-up PR: wrap the `relation_sizes` query (and
  only that one — `list_sessions`/`list_locks` never touch user tables) with
  a short `SET LOCAL lock_timeout` before running it, or run it as a
  statement-level timeout at the driver layer, so a snapshot refresh still
  reaches the UI with sessions/locks/blocking-chain data even while a table
  is contended. `relation_sizes` already has a non-fatal error path
  (`Vec::new()` + a `tracing::warn!`), so this would be a drop-in guard, not
  a new failure mode.

## Non-blocking follow-ups for later

- `blocking_chains` is lock-row granularity: a backend holding two different
  contended locks produces two separate chain lines instead of one merged
  per-backend view. Matches the Stitch screen 68 mock (one row per lock) but
  could be consolidated later if it reads as noisy with many tables locked at
  once (observed first-hand: the Database Explorer's own schema
  introspection queued ~8 additional waiting lock rows on `pg_catalog`
  relations during manual testing once one user table was exclusively
  locked, which is correct but busy).
- No light-mode or non-1440×900 screenshots were captured for this PR (see
  `VERIFICATION.md` for why) — worth a quick follow-up pass once a light-mode
  toggle repro is handy, though no code in this change is theme-specific (all
  colors come from `cx.theme()`/`tokens`, same as the rest of the panel).
