# Checklist — Sessions and Locks

- [x] Read existing `crates/gpui-app/src/monitoring/*` and
      `crates/core/src/domain/monitoring.rs` to confirm the session/lock data
      model already carries everything needed (no protocol change).
- [x] Read Stitch screens 68 and 69 (HTML + PNG) for the exact filter buckets,
      blocking-chain wording, and preflight layout.
- [x] Add `monitoring/filters.rs`: `SessionStateFilter`, `waiting_backend_ids`,
      `state_counts`, `blocker_of`, `blocked_by_backend`, `blocking_chains`.
- [x] Unit tests for every function in `filters.rs`
      (`monitoring/tests/filters_tests.rs`), including a fixture matching the
      Stitch screen 68 counts (6/2/1/1) and a cycle-guard regression test.
- [x] Wire the segmented state filter into the session list header
      (`render_session_filter_bar`, `TabBar`/`Tab`, same pattern as the
      workload sort tabs).
- [x] Tag "blocked" sessions in the list and show which pid they are waiting
      on.
- [x] Add the "Blocking chains" group box (`render_blocking_chains`) below
      the existing lock list.
- [x] Replace the generic Cancel/Terminate confirmation with
      `render_backend_preflight`: signal name, generated statement preview,
      backend metadata, and blocked-by / blocking-N-sessions impact.
- [x] `cargo +nightly fmt --all -- --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace`
- [x] `python3 tools/cc-scan.py . --fail-on error`
- [x] Runtime screenshots against a live blocked PostgreSQL scenario: the
      state filter, a blocked session, the blocking-chain section, and both
      Cancel/Terminate preflight variants. Captured in dark mode at 1440x900
      only — see `VERIFICATION.md` for the gap (light mode + other sizes not
      captured).
- [ ] PR opened ready for review, assignee set, review requested
      (review request expected to 422 — the PR author can't be its own
      reviewer).
