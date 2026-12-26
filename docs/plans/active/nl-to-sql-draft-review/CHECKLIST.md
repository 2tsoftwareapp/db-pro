# Checklist — NL-to-SQL Draft Review (screen 19)

- [x] Read SCREENS.md item 19 + Stitch screen 35 HTML for the exact toolbar/copy.
- [x] Audited the existing `ApplyPatch` confirmation flow (`agent/confirmation_view.rs`,
      `agent/document.rs`, `agent/actions.rs`) and the `QueryWorkbench::open_sql` tab API.
- [x] Added `AgentPanel::patch_draft` (editable `TextareaState`), reseeded per `run_id`.
- [x] Replaced the `ApplyPatch` branch's actions with "Insert into editor" / "Discard".
- [x] Replaced the `ApplyPatch` branch's body with the editable draft + "Not run" tag +
      execution-guard copy; kept the read-only diff view unchanged for every other
      confirmation kind.
- [x] Added `agent_patch_draft` deterministic capture state + `seed_capture_patch_draft`.
- [x] `cargo +nightly fmt --all -- --check`
- [x] `cargo clippy -p db-pro-gpui --all-targets -- -D warnings`
- [x] `cargo test -p db-pro-gpui --bins` (478 passed)
- [x] `cargo test --workspace --no-fail-fast`
- [x] `python3 tools/cc-scan.py <changed files> --fail-on error` (100/100, 0 findings)
- [x] Runtime screenshots (dark, 1280×900 and 1920×1080) via the new capture state.
- [ ] Light-mode screenshot (not verified — see VERIFICATION.md gaps).
- [x] Rebased onto latest `main` (after screen 18's #697 merged); no conflicts.
- [x] Opened PR, ready for review, assignee set.
