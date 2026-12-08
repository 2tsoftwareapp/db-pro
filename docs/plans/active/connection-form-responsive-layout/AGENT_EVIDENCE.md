# Agent evidence — Connection Form Responsive Layout

## 1. Claim

| Field | Value |
|---|---|
| Agent identity | Codex |
| Issue(s) | Layout audit §4.4; cross-cutting L1 |
| Task state | Review |
| Baseline SHA | `335abe9d8fdf329b829d272ddcaea25016ab4234` |
| Branch / PR | `main` / no PR |
| Scope interpretation | Adapt core New/Edit Connection fields to local available width using the existing shared FormGrid. |
| Out of scope | Advanced option subpanels, dialog/provider behavior and persistence. |

## 2. Progress checkpoint

- Current HEAD: `cdc61721807441aff400ccadeca2aa9f89f4ca9f`
- Completed acceptance rows: core field pairs use local-width `FormGrid`; SQLite Browse stacks at compact width; 3 layout tests pass; 480×800 and 1280×800 light/dark captures inspected.
- Remaining acceptance rows: exact 1440×900 and 1920×1080 captures in both themes; advanced-panel migration is a separately scoped follow-up.
- Findings / risks: P2 — advanced cloud/certificate/SSH/tags subpanel rows remain outside scope; exact-size runtime evidence is pending.
- Tests already run: `cargo +1.100.1 test -p db-pro-app connection::layout::tests -- --test-threads=1` → 3 passed / 0 failed / 0 ignored, exit 0.
- Dependency / blocker changes: none

## 3. Implementation handoff / review request

| Field | Value |
|---|---|
| Exact SHA | `cdc61721807441aff400ccadeca2aa9f89f4ca9f` |
| Commit list | `cdc61721 fix(ui): adapt connection forms to compact layouts` |
| File / surface inventory | `connection/form_fields.rs` — general/server fields use local-width responsive cells; `connection/layout.rs` — FormGrid adapter and SQLite row width; `connection/view.rs` — stack SQLite Browse at compact width; `connection/tests/layout_tests.rs` — layout geometry tests; `workspace/workspace_actions.rs` + `native-app/capture.rs` — deterministic SQLite capture; plan/evidence files — lifecycle and screenshots. |
| Acceptance mapping | Compact core field rows → FormGrid adapter and two geometry tests; SQLite Browse → narrow layout and two light/dark captures; standard state behavior → 1280×800 normal/loading/error captures in both themes; exact taller viewports → pending due host cap. |
| Commands and counts | Focused tests: 3 passed / 0 failed / 0 ignored; app check, capture build, format check, UI architecture check, release build and `git diff --check` all passed (see `VERIFICATION.md`). |
| CI run IDs / status | Not run; no CI run on local `main`. |
| Known limitations | Exact 1440×900 and 1920×1080 viewport captures are pending; advanced connection subpanels remain fixed-layout follow-up. |
| Migrations / config implications | None; capture-only `DB_PRO_CAPTURE_SQLITE_CONNECTION` fixture was added. No persisted data or provider contract changes. |
| Out-of-scope changes | Advanced cloud, SSL certificate, SSH and tags subpanel rows; unrelated dirty workspace changes were not staged. |

## 4. Review outcome

| Field | Value |
|---|---|
| Reviewed SHA | `cdc61721807441aff400ccadeca2aa9f89f4ca9f` |
| Verdict | ACCEPT WITH P2 — implementer self-review only; no independent reviewer |
| P0 / P1 / P2 counts | 0 / 0 / 1 open follow-up (`advanced_panels.rs:161,238`) |
| CI disposition | Focused local gates passed; no CI run |
| Findings | Advanced option rows still use the legacy fixed `form_row` at the implementation SHA above; exact-size runtime evidence is also pending. Both are recorded as scope/verification follow-ups. |
| Next task(s) unblocked | Migrate advanced connection subpanels as a separate audit slice after the compact core form review. |

## 5. Research / audit handoff

- Source date: 2026-12-09.
- Source references: `docs/ui-audit/2026-12-07-layout-upgrade-audit/LAYOUT_UPGRADE_RECOMMENDATIONS.md` §3 L1 and §4.4; `crates/app/src/connection/form_fields.rs`; `crates/ui/src/components/form/grid.rs`; `crates/ui/src/components/common/layout.rs`.
- Factual findings: At baseline SHA above the core form rows use weighted fixed widths; shared dialog geometry clamps requested width/body height to the viewport.
- Inference: Compact parent widths make fixed row layouts less useful; `FormGrid` is the existing local-width responsive primitive.
- Decision / recommendation: Migrate core field groups and SQLite path controls; preserve advanced subpanels for a separate follow-up.
- Unresolved questions: None about code scope.

## 6. Tổng kết bằng tiếng Việt

Đã chuyển các hàng chính của New/Edit Connection sang `FormGrid`, để trường tự
xếp một cột khi panel hẹp; nút Browse SQLite cũng xuống dưới đường dẫn và vẫn
truy cập được. Test layout và capture compact/standard đã đạt. Capture cao bị
host giới hạn ở 838 điểm logic; các panel nâng cao và viewport exact vẫn mở.
