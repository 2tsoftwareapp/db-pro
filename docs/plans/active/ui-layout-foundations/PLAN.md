# UI Layout Foundations

State: RUNTIME_VERIFY.

## Goal

Implement the approved L0–L4 shared layout foundations from the 2026-12-07 layout audit for the native egui UI, and demonstrate their compact, medium and wide behavior in Component Gallery.

## Scope

- Shared width tiers, based on immediate parent width, with audit thresholds `<520`, `520–900`, `>900` logical points.
- FormGrid, ActionRow, split-panel policy, and full-value metadata access.
- Explicit public exports and Gallery examples in light and dark themes.

Feature-by-feature migrations from the audit are separate follow-up slices after these foundations have focused runtime evidence. This plan does not change database behavior, saved workspace formats, GPUI, or archived frontend code.

## Architecture

Use `crates/ui/src/components/responsive_layout` for shared width and panel decisions; add FormGrid alongside the existing FormField and compose it with ResponsiveGrid; add action-row policy beside the existing chrome Toolbar; use existing Tooltip and truncation helpers for full-value access. All newly public API is re-exported by name in `crates/ui/src/components/mod.rs` and `crates/ui/src/lib.rs`. Component Gallery owns the interactive width specimens.

## Acceptance criteria

- Width selection is deterministic at exact tier boundaries, for negative/non-finite widths, and inside narrow child panels.
- FormGrid chooses no more columns than fit its configured minimum cell width and keeps fields bounded to their cells.
- ActionRow preserves its primary/action safety group at narrow widths and directs lower-priority actions to the caller-owned overflow path before compressing primary controls.
- Panel policy preserves the primary surface's configured minimum and selects inline, collapsed, or overlay presentation deterministically.
- Truncated metadata has a full-value access path and does not reserve more width than configured.
- Component Gallery demonstrates all primitives at compact/medium/wide parent widths in both themes with realistic long names, helper/error text and dense actions.
- Focused tests, architecture checks, formatting, affected crate check/tests, locked native release build, and reviewed runtime captures at 1280×800, 1440×900 and 1920×1080 pass.

## Plan

See `docs/superpowers/plans/2026-12-08-ui-layout-foundations.md` for file-level tasks, public interfaces, test names and verification commands.
