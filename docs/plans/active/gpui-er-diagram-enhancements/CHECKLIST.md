# GPUI ER diagram enhancements checklist

- [x] Scope and non-goals explicit
- [x] Filter box over the diagram's current scope, with a Clear button
- [x] Relationships / Entities tabbed structured list, filtered by the same query
- [x] Relationship Inspector: endpoints, cardinality, constraint name, `ON UPDATE` / `ON DELETE`
- [x] `on_update` / `on_delete` threaded through runtime and protocol layers
- [x] Unit tests for the filter predicates, cardinality and the inspector's fallback text
- [x] Capture harness: `er_diagram_inspector` and `er_diagram_entities` states
- [x] `cargo +nightly fmt --all -- --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace` (one pre-existing root-user failure, unrelated)
- [x] `python3 tools/cc-scan.py . --fail-on error`
- [x] Runtime check: SQLite (dark and light, 1440x900)
- [ ] Runtime check: PostgreSQL
- [ ] macOS runtime check
- [ ] Independent review
