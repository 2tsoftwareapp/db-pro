# Screen 17 — Sessions and Locks

**State:** RUNTIME_VERIFY
**Branch:** `feature/sessions-and-locks`
**Goal:** Stitch screens 68 ("Active Sessions & Locks") and 69 ("Session
Cancel — Preflight"). The app already lists sessions and locks and can
Cancel/Terminate a backend with a confirmation step (`crates/gpui-app/src/
monitoring.rs`). This screen adds the three gaps SCREENS.md calls out:
filtering sessions by backend state, a blocking-lock-chain view, and a richer
preflight before sending a cancel/terminate signal.

## Baseline

`MonitoringPanel` (PostgreSQL + SQLite, driven by `MonitoringService`) already
had:
- A session list with a binary "active only" toggle (state == active or idle
  in transaction).
- A flat lock list, each row showing its own `blocked by <pid>` when present.
- Cancel/Terminate per session, gated to non-current, non-SQLite backends,
  behind a single generic confirmation box (verb + query preview + confirm
  button).

All the data needed for this screen (`MonitorSession`, `MonitorLock` with
`blocker_pid`) already existed in `db_pro_core::domain::monitoring`; no
protocol or backend change was needed.

## Scope

- `crates/gpui-app/src/monitoring/filters.rs` (new): pure, GPUI-free logic —
  `SessionStateFilter` (All / Active / Idle in transaction / Waiting on lock),
  `waiting_backend_ids`, `state_counts`, `blocker_of`, `blocked_by_backend`,
  and `blocking_chains` (transitive walk from a waiting lock up to the
  backend that holds it outright, with a cycle guard).
- `crates/gpui-app/src/monitoring/view.rs`: a segmented `TabBar` filter bar
  (same pattern as the workload sort tabs) replacing the old toggle button; a
  "blocked" tag + "waiting on PID N" hint on session rows; a dedicated
  `render_backend_preflight` for Cancel/Terminate showing the signal
  (SIGINT/SIGTERM), the exact `pg_cancel_backend`/`pg_terminate_backend`
  statement that will run, and the lock impact (what it is blocked by, and/or
  how many other sessions it is itself blocking).
- `crates/gpui-app/src/monitoring/sections.rs`: `render_blocking_chains`, a
  new "Blocking chains" group box rendering each chain as `PID … waiting
  MODE on RELATION → … → blocked by PID …`.
- `crates/gpui-app/src/monitoring.rs`: `MonitoringPanel.active_only: bool`
  replaced by `session_filter: SessionStateFilter`.

## Decisions

- The state filter is computed from the snapshot, not stored per-connection:
  switching connections or refreshing does not need to reset it specially.
- "Active" and "Waiting on lock" are disjoint even though PostgreSQL reports
  `state = 'active'` for a backend blocked on a heavyweight lock — the lock
  table (not the session row) decides membership, matching the Stitch mock's
  counts (6 total, 2 active, 1 idle in transaction, 1 waiting).
- Backend signal statements shown in the preflight (`SELECT
  pg_cancel_backend(…)`) are display-only text built from an already-typed
  `i64` backend id; the command actually sent still goes through the typed
  `UiCommand::MonitoringCancelBackend` / `MonitoringTerminateBackend` path
  with the existing `expected_backend_start` guard against pid reuse. No new
  SQL is built or executed.
- Preflight shows *both* directions of lock impact when relevant: if the
  target is itself waiting, who is blocking it; if the target is itself a
  blocker, how many other sessions its cancellation would unblock. The Stitch
  mock only shows the first (canceling the waiter); the second is at least as
  useful for an operator trying to unstick a queue and was added without
  changing the existing confirm/cancel flow.
- SQLite has no sessions/locks concept; the filter bar and blocking-chain
  section are gated behind `snapshot.local.is_none()`, same as the existing
  session/lock sections.

## Known limitations

- `blocking_chains` is lock-granularity, so a backend holding two different
  locks that are each separately waited on produces two chain entries instead
  of one merged per-backend view. Matches the Stitch mock's one-row-per-lock
  "Blocking Lock Chain" panel.
- No auto-refresh/polling; the chain and filter counts are only as fresh as
  the last manual/periodic snapshot refresh (unchanged from before this
  screen).
