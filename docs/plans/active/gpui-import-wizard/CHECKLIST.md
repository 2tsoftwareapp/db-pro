# Checklist: Import wizard (screen 12)

- [x] Read SCREENS.md + the 4 Stitch import screens (17-20) and their PNGs
- [x] Design `ImportStep` wizard state and `plan.rs` mapping/validation model
- [x] Implement Step 1 (Source File): target input, header checkbox, load/paste CSV
- [x] Implement Step 2 (Mapping & Validation): auto-match, include/ignore toggle,
      per-column status tags, blocking-error summary
- [x] Implement Step 3 (Review & Run): generated SQL preview, Apply via the existing
      reviewed-write confirmation flow
- [x] Reset wizard state after a successful write (`invalidate_import_parse`)
- [x] Unit tests for `plan.rs` (mapping, status, projection, width validation)
- [x] Extract shared `sql_preview_box` helper to remove a cc-scan DUPLICATE_BLOCK
- [x] Move new `px(...)` literals into design tokens to stay under the
      `style_guard_tests` literal budget
- [x] `cargo +nightly fmt --all -- --check`
- [x] `cargo clippy --workspace --all-targets -- -D warnings`
- [x] `cargo test --workspace` (436 gpui-app tests pass)
- [x] `cargo check --release -p db-pro-gpui`
- [x] `python3 tools/cc-scan.py . --fail-on error` (0 errors)
- [x] Manual runtime verification under Xvfb: Source → Mapping → Review → Apply →
      write completed, dark + light, plus a ragged-CSV validation-error state
- [x] Write PLAN.md / CHECKLIST.md / FINDINGS.md / VERIFICATION.md
- [ ] Commit, push `feature/gpui-import-wizard`, open PR (ready for review)
- [ ] Update project memory
