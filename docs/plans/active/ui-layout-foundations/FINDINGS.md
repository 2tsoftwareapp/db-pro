# Findings

## Source audit findings

Source: `docs/ui-audit/2026-12-07-layout-upgrade-audit/LAYOUT_UPGRADE_RECOMMENDATIONS.md`, audit baseline `a15b70b1e5bd3074e408ff333ab593c17aff2040`, committed in latest audit commit `80b827ecdcdcbabf93783812e7d2f75fad45db7f`.

- **L0:** feature code lacks a shared compact/medium/wide width vocabulary even though `ResponsiveGrid` already measures local width.
- **L1:** `FormField` owns field rendering/validation but no shared multi-field responsive layout exists; several feature forms use fixed widths.
- **L2:** existing `Toolbar` provides frame and spacing only; feature toolbars independently choose wrapping and overflow behavior.
- **L3:** query docks, result inspector and sidebars use separate sizing decisions; no shared pure panel policy is present in `crates/ui`.
- **L4:** `truncate_ellipsis` and tooltips exist, but full-value access remains inconsistently applied to metadata across feature views.

## Runtime verification finding

The current Mac host has a 2560×1600 Retina display, which provides a 1280×800 logical work area. The capture engine can produce 1280×800 exactly, but taller requested windows are clipped to a 1676-pixel framebuffer height (838 logical points). Native Gallery screenshots were inspected for all six requested viewport/theme combinations; the 1440×900 and 1920×1080 exact-height visual acceptance checks remain open. Preserve the PNGs in `evidence/` and rerun the taller captures on a host/display that can provide the requested logical height.

The audit is code-only and makes design recommendations, not runtime defect claims. This remediation first supplies reusable foundations and Gallery specimens; it does not claim the feature views are migrated.

## Decisions

- Reuse existing `ResponsiveGrid`, `FormField`, `Toolbar`, `Tooltip`, theme tokens and truncation helpers.
- Keep panel state/persistence at the feature caller; shared policy computes layout only.
- Preserve the DB Pro dense IDE hierarchy and safety-action visibility.
