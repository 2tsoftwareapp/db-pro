# Schema Compare (screen 14) — Checklist

## Planning
- [x] Evidence and failure scenario recorded
- [x] Scope/non-goals explicit
- [x] PostgreSQL/SQLite support matrix explicit

## Implementation
- [x] Smallest coherent implementation complete
- [x] Safety/capability rules respected (migration planning unchanged; scope only affects comparison, never mutation)
- [x] Cache/state invalidation accounted for (`set_scope` recomputes locally; `clear_comparison`/fresh compare reset `diff_filter`/`selected_object`)

## Tests
- [x] Regression tests added for important invariants (11 new tests: table/column/FK/index/view/trigger/function diffing, excluded-category Unknown reporting, report generation)
- [x] PostgreSQL evidence recorded or explicitly pending/N/A — unit tests only (protocol-level fixtures), not driven live in this change
- [x] SQLite evidence recorded or explicitly pending/N/A — unit tests + runtime screenshot against seeded sample SQLite DB

## Review
- [x] Architecture review complete (self-review; see FINDINGS.md)
- [x] Correctness/security review complete (self-review; see FINDINGS.md)
- [x] P0 = 0
- [x] P1 = 0

## Runtime
- [x] UI → command → backend → DB → introspection → UI verified when applicable (driven headless against seeded SQLite sample DB)
- [x] VERIFICATION.md contains actual commands/evidence
- [x] STATUS.md matches state/folder
