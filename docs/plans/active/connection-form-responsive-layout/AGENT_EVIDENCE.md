# Agent evidence — Connection Form Responsive Layout

## 1. Claim

| Field | Value |
|---|---|
| Agent identity | Codex |
| Issue(s) | Layout audit §4.4; cross-cutting L1 |
| Task state | Review |
| Baseline SHA | `335abe9d8fdf329b829d272ddcaea25016ab4234` |
| Branch / PR | `main` / no PR |
| Scope interpretation | Adapt core and advanced New/Edit Connection fields to local available width using the existing shared FormGrid. |
| Out of scope | Dialog/provider behavior and persistence. |

## 2. Progress checkpoint

- Current HEAD: `4f4c2afef56ff5d6556ed083aba1fd0b311afce0`
- Completed acceptance rows: core and SSL/SSH rows use local-width `FormGrid`; SQLite Browse and compact Cloud preset Apply remain reachable; 3 layout tests pass; prior 480×800 and 1280×800 core captures were inspected in both themes.
- Remaining acceptance rows: inspect advanced panels at compact and standard widths; capture exact 1440×900 and 1920×1080 sizes in both themes.
- Findings / risks: P2 — advanced-panel visual evidence and exact-size runtime evidence remain pending.
- Tests already run: `cargo +1.100.1 test -p db-pro-app connection::layout::tests -- --test-threads=1` → 3 passed / 0 failed / 0 ignored, exit 0; latest app check, format, UI architecture, capture build and release build passed.
- Dependency / blocker changes: none

## 3. Implementation handoff / review request

| Field | Value |
|---|---|
| Exact SHA | `4f4c2afef56ff5d6556ed083aba1fd0b311afce0` |
| Commit list | `cdc61721 fix(ui): adapt connection forms to compact layouts`; `a050c65b docs: pin connection form runtime evidence sha`; `4f4c2afe fix(ui): adapt advanced connection panels` |
| File / surface inventory | `connection/form_fields.rs` — core fields use responsive cells; `connection/advanced_panels.rs` — SSL/SSH fields use responsive cells and compact Cloud preset Apply stacks; `connection/layout.rs` — FormGrid adapter and SQLite width; `connection/view.rs` — compact SQLite Browse; `connection/tests/layout_tests.rs` — two-/four-cell geometry; `workspace/workspace_actions.rs` + `native-app/capture.rs` — deterministic advanced fixture; plan/evidence files — lifecycle record. |
| Acceptance mapping | Compact core field rows and four-cell SSH row → responsive grid; SQLite Browse and Cloud preset Apply → compact layout; prior standard core states → 1280×800 captures in both themes; advanced-panel visuals and exact taller viewports → pending. |
| Commands and counts | Focused tests: 3 passed / 0 failed / 0 ignored; app check, capture build, format check, UI architecture check, release build and `git diff --check` passed (see `VERIFICATION.md`). |
| CI run IDs / status | Not run; no CI run on local `main`. |
| Known limitations | Advanced-panel screenshots and exact 1440×900 / 1920×1080 captures remain pending; host caps taller captures at 838 logical points. |
| Migrations / config implications | None; capture-only `DB_PRO_CAPTURE_SQLITE_CONNECTION` fixture was added. No persisted data or provider contract changes. |
| Out-of-scope changes | Tags, authentication and provider behavior; unrelated dirty workspace changes were not staged. |

## 4. Review outcome

| Field | Value |
|---|---|
| Reviewed SHA | `4f4c2afef56ff5d6556ed083aba1fd0b311afce0` |
| Verdict | ACCEPT WITH P2 — implementer self-review only; no independent reviewer |
| P0 / P1 / P2 counts | 0 / 0 / 2 open verification gates (advanced-panel visuals; exact viewport captures) |
| CI disposition | Focused local gates passed; no CI run |
| Findings | Advanced SSL/SSH rows now use responsive cells at this SHA. A compact advanced fixture was launched, but automatic capture stayed at the initial scroll position; advanced visual verification and exact-size runtime evidence remain pending. |
| Next task(s) unblocked | Collect advanced-panel visual evidence and exact viewport captures when the host can render the required sizes. |

## 5. Research / audit handoff

- Source date: 2026-12-08.
- Source references: `docs/ui-audit/2026-12-07-layout-upgrade-audit/LAYOUT_UPGRADE_RECOMMENDATIONS.md` §3 L1 and §4.4; `crates/app/src/connection/form_fields.rs`; `crates/ui/src/components/form/grid.rs`; `crates/ui/src/components/common/layout.rs`.
- Factual findings: At baseline SHA above the core form and advanced SSL/SSH rows use weighted fixed widths; shared dialog geometry clamps requested width/body height to the viewport.
- Inference: Compact parent widths make fixed row layouts less useful; `FormGrid` is the existing local-width responsive primitive.
- Decision / recommendation: Migrate core and advanced field groups plus SQLite path controls; preserve provider behavior.
- Unresolved questions: None about code scope.

## 6. Tổng kết bằng tiếng Việt

Đã chuyển các hàng chính, SSL và SSH của New/Edit Connection sang `FormGrid`;
Browse SQLite và Apply Cloud preset vẫn truy cập được khi panel hẹp. Ba test
layout và các build/check cục bộ đã đạt. Ảnh các panel nâng cao và viewport
1440×900 / 1920×1080 vẫn còn thiếu; host giới hạn capture cao ở 838 điểm logic.
