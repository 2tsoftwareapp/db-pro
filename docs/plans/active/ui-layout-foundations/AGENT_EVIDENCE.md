# Agent evidence — UI Layout Foundations

## 1. Claim

| Field | Value |
|---|---|
| Agent identity | Codex |
| Task state | Review |
| Baseline SHA | `80b827ecdcdcbabf93783812e7d2f75fad45db7f` |
| Branch / PR | `main` / no PR |
| Scope | Implement approved L0–L4 native UI layout foundations and Gallery specimens. |
| Out of scope | Migration of every audited feature surface; database behavior; GPUI and archived frontend. |

## 2. Progress checkpoint

- [x] Read latest audit report and handoff.
- [x] Inspect existing ResponsiveGrid, FormField, Toolbar, Tooltip, tokens, Gallery and UI rules.
- [x] Prepare and obtain approval for design document; independent builder check found no blocking questions.
- [x] Implement width tier, FormGrid and ActionRow policy with focused tests.
- [x] Implement panel policy, MetadataText and Gallery specimens.
- [x] Verify available runtime captures in light/dark themes; exact 1440×900 and 1920×1080 logical heights remain blocked by the host work area.

## 3. Implementation handoff / review request

Implementation is in the local working tree based on the audited baseline SHA above; the implementation commit SHA will be recorded after the scoped commit is created.

- Added `WidthTier` and `width_tier` to `responsive_layout`, using the immediate parent width and the audited 520/900-point boundaries.
- Added `FormGrid`, capped at two columns and composed from `ResponsiveGrid`.
- Added pure `ActionRowMetrics`/`action_row_metrics` policy; callers retain action rendering and overflow ownership.
- Added pure `PanelPolicy` decisions for inline, overlay and collapsed presentation; callers retain panel state.
- Added `MetadataText`, which truncates by measured width, keeps the full semantic value and exposes the full value through the existing tooltip.
- Added adaptive Gallery specimens for compact, medium and wide widths, helper/error and empty states, long metadata, action overflow and panel policy.
- Added named public exports, API/README documentation and focused tests in sibling `tests/` directories.
- PostgreSQL and SQLite are unaffected because this change is layout-only.

Verification run on this working tree:

| Check | Result |
|---|---|
| `cargo +1.100.1 test -p db-pro-ui -- --test-threads=1` | PASS — 826 passed |
| `cargo +1.100.1 test -p db-pro-ui metadata_text -- --test-threads=1` | PASS — 4 passed |
| `cargo +1.100.1 test -p db-pro-app component_gallery -- --test-threads=1` | PASS — 5 passed |
| `cargo +1.100.1 check -p db-pro-app` | PASS |
| `bash scripts/check-ui-architecture.sh` | PASS |
| `cargo +1.100.1 fmt --all -- --check` | PASS |
| `cargo +1.100.1 build --release --locked -p db-pro-native` | PASS |

Six runtime Gallery captures were inspected (1280×800 logical exact; 1440×900 and 1920×1080 requests were clipped to 838 logical points high by the host). Therefore the exact-height visual acceptance gate remains open and the feature stays in `RUNTIME_VERIFY`.

## 4. Review outcome

| Field | Value |
|---|---|
| Reviewed SHA | To be recorded after the scoped local implementation commit |
| Verdict | ACCEPT WITH P2 — implementation reviewed; exact-height capture evidence remains pending |
| P0 / P1 / P2 counts | Introduced: 0 / 0 / 1 (host-capped viewport evidence) |
| CI disposition | Local checks listed above passed; CI not run |

## 5. Research / audit handoff

- Source reference: `docs/ui-audit/2026-12-07-layout-upgrade-audit/LAYOUT_UPGRADE_RECOMMENDATIONS.md`.
- Baseline/source assertions use audit SHA `80b827ecdcdcbabf93783812e7d2f75fad45db7f` and parent source baseline `a15b70b1e5bd3074e408ff333ab593c17aff2040` as declared by the report.
- `ui-ux-pro-max` searches returned web-only overflow guidance on both targeted queries; no native-egui-specific match was verified. Design decisions therefore use repository UI rules and existing native components.
- Decision: implement L0–L4 foundations first; defer feature migrations to follow-up slices.

## 6. Tổng kết bằng tiếng Việt

Đã triển khai các nền tảng L0–L4 cùng kiểm thử, tài liệu và Gallery specimen; các kiểm tra Rust/UI liên quan đều qua. Runtime đã có ảnh light/dark, nhưng host chỉ cấp tối đa 838 logical points cho hai viewport cao hơn, nên plan còn ở `RUNTIME_VERIFY` cho đến khi có capture đúng chiều cao.
