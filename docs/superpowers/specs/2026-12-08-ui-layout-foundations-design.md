# UI Layout Foundations — Design

## Intent

Implement the shared layout contracts L0–L4 from `docs/ui-audit/2026-12-07-layout-upgrade-audit/LAYOUT_UPGRADE_RECOMMENDATIONS.md` for DB Pro's native egui UI. This gives feature authors consistent, locally responsive primitives for dense forms, action rows, split panels, and long metadata. Component Gallery will demonstrate the contracts so later feature migrations can use and verify them.

## Why

The audit found that the product already has `ResponsiveGrid`, `Container`, `FormField`, theme spacing tokens, tooltip and split-view patterns, but feature views apply them inconsistently. Fixed widths and ad-hoc rows cause crowding, clipped actions, and inconsistent access to truncated values. The foundation must reuse those pieces instead of creating overlapping utilities.

## Goals

- Define one width tier from the immediate parent width: compact `<520` logical points, medium `520–900`, wide `>900`.
- Provide reusable form layout that places fields in one or two columns only when each cell meets its configured minimum useful width, with stable label/helper/error alignment and token-based rhythm.
- Provide action-row layout with explicit context, input/filter, primary-action, and secondary-action groups; preserve primary and safety actions while lower-priority presentation actions wrap or move to caller-owned overflow.
- Provide a shared split-panel sizing policy that respects primary and inspector minimums, maximum proportion, and collapse/overlay decisions. Callers retain ownership of interaction state and persistence.
- Provide a reusable full-value access pattern for truncated metadata, using the existing tooltip/copy primitives where applicable.
- Demonstrate compact, medium, and wide behavior in Component Gallery in both themes.

## Non-goals

- Migrating every feature surface from the audit in this foundation change. Connection, Query Workbench, Result Grid, Table, Schema Workbench, and other migrations follow as separate slices after the primitives are reviewed.
- Changing DB Pro's visual identity, increasing global whitespace, or adding decorative cards/borders.
- Changing feature semantics, database behavior, workspace persistence formats, GPUI, or archived frontend code.
- Making arbitrary horizontal rows responsive without defining their content/action priority.

## Product and implementation constraints

- The shipping product UI is native Rust/egui. No React, web CSS, Node, or WebView patterns apply.
- `RULES.md` is mandatory: view controls use core components, spacing and colors use DB Pro tokens, and new components cover light/dark plus default/hover/active/focus/disabled states when interactive.
- `crates/ui/src/lib.rs` exposes a named public API; new public components must be re-exported explicitly.
- Prefer extending `ResponsiveGrid`, `FormField`, existing tooltip/menu, and split-layout patterns when they satisfy the contract. Do not add duplicate primitives.
- Local available width drives every tier and layout decision; window width alone is insufficient inside sidebars and docks.
- DB Pro remains dense but legible. Preserve editor/grid/canvas space, task-oriented hierarchy, and all safety-critical actions.

## Design decisions

1. Width tiers are a shared vocabulary; `ResponsiveGrid` remains the calculation base for column counts. Tier boundaries are the audit's suggested 520/900 logical-point values.
2. `FormGrid` composes existing `FormField` rather than reimplementing labels, input semantics, or validation. It chooses columns from local width and caller-provided minimum cell width.
3. `ActionRow` represents ordered groups and their priority. It does not infer which actions are destructive or synthesize feature-specific menus; callers mark priority and supply overflow content.
4. Split policy is a pure layout decision/configuration layer, not a new state store. Feature callers retain collapse state and persistence while using common minimum/maximum and primary-surface rules.
5. Full-value behavior must not rely on ellipsis alone. Prefer existing tooltip/copy components; only add a small shared wrapper if the caller cannot use those directly.
6. Gallery examples use realistic long labels, helper/error text, dense action groups, and narrow parent widths. No decorative design changes are part of this work.

## Acceptance criteria

- Pure layout decisions handle widths below zero, non-finite values, exact tier boundaries, insufficient cell width, and zero-width parents without panic or overflow.
- At compact width, forms use one column, action priority remains stable, and split policy preserves the primary surface or selects the documented collapsed/overlay state.
- At medium and wide widths, additional columns/panels appear only when all configured minimum widths fit.
- Truncated values expose the full string through the standard access path; secondary metadata never displaces required actions.
- Gallery specimens show all three width tiers with both light and dark theme tokens.
- UI architecture rules, focused component tests, `cargo +1.100.1 fmt --all -- --check`, affected crate tests/checks, and locked native release build pass.
- Runtime captures of the changed Gallery surfaces are inspected at 1280×800, 1440×900, and 1920×1080 in light/dark, including compact, error/helper, and empty specimen states where applicable.

## What remains to the builder

Inspect the actual menu, tooltip, split and gallery APIs before choosing exact public method signatures. Keep the smallest surface that expresses the contracts; record any change to these design decisions for approval before implementing dependent feature migrations.

## Builder check

An independent native Rust/egui builder review found no unresolved question that would change the plan. Exact public signatures remain an implementation decision as stated above.
