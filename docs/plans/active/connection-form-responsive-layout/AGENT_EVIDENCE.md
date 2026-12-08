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

- Current HEAD: `335abe9d8fdf329b829d272ddcaea25016ab4234`
- Completed acceptance rows: core field pairs use local-width `FormGrid`; SQLite Browse stacks at compact width; 3 layout tests pass; 480×800 and 1280×800 light/dark captures inspected.
- Remaining acceptance rows: exact 1440×900 and 1920×1080 captures in both themes; advanced-panel migration is a separately scoped follow-up.
- Findings / risks: P2 — advanced cloud/certificate/SSH/tags subpanel rows remain outside scope; exact-size runtime evidence is pending.
- Tests already run: `cargo +1.100.1 test -p db-pro-app connection::layout::tests -- --test-threads=1` → 3 passed / 0 failed / 0 ignored, exit 0.
- Dependency / blocker changes: none

## 3. Implementation handoff / review request

Implementation handoff pending final SHA and quality gates. Changed paths are
`crates/app/src/connection/{layout.rs,form_fields.rs,view.rs,tests/layout_tests.rs}`,
`crates/app/src/workspace/workspace_actions.rs`, `crates/native-app/src/capture.rs`,
the plan and its runtime evidence. The standard dialog dimensions remain
clamped by shared dialog geometry. Core fields wrap; advanced subpanels are not
claimed as migrated.

## 4. Review outcome

| Field | Value |
|---|---|
| Reviewed SHA | Pending final local commit |
| Verdict | Review pending final quality gates |
| P0 / P1 / P2 counts | 0 / 0 / 1 scoped P2 follow-up |
| CI disposition | Local focused tests, check, formatting, UI architecture and release build passed; no CI run |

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
