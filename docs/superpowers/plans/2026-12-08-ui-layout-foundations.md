# UI Layout Foundations Implementation Plan

> **For agentic workers:** Use the executing-plans skill to implement this plan task-by-task.

**Goal:** Deliver L0–L4 shared native layout contracts for compact, medium and wide panels.

**Architecture:** Extend the public `responsive_layout` primitives; compose forms from `ResponsiveGrid` and `FormField`; extend chrome toolbar layout with explicit action zones; keep split state with callers and expose deterministic sizing metrics; render full metadata through a small shared component and existing Tooltip. Update Component Gallery as the reference consumer.

**Tech Stack:** Rust 1.100.1, egui/eframe, `db-pro-ui`, `db-pro-app`.

**Spec:** `docs/superpowers/specs/2026-12-08-ui-layout-foundations-design.md`.

## Global Constraints

- Follow `RULES.md`: components-first controls, `DbProTheme` and tokens for color/spacing, named public re-exports, separate `tests/` files.
- Use immediate parent width, not viewport width, for every width-tier decision.
- Preserve dense IDE hierarchy and keep primary/safety actions available at compact widths.
- No feature-wide migration beyond Component Gallery specimens in this plan.

## Review Focus

- Exact 520/900 boundaries and non-finite widths → width-tier unit tests.
- Cell width smaller than field minimum / zero-width parent → FormGrid UI tests.
- Primary action still visible when secondary groups overflow → ActionRow layout tests.
- Inspector does not consume the editor/grid primary minimum → panel policy boundary tests.
- Unicode long names are truncated safely and accessible in full → MetadataText tests.

---

## Task 1: Width tier contract

**Files:** modify `crates/ui/src/components/responsive_layout/ui.rs`, `mod.rs`; test `crates/ui/src/components/responsive_layout/tests/ui_tests.rs`; update API/README.

**Interface:** `pub enum WidthTier { Compact, Medium, Wide }`; `pub fn width_tier(available_width: f32) -> WidthTier`. Normalize width with existing `finite_nonnegative`; `<520` is Compact, `520..=900` Medium, `>900` Wide.

- [x] Add `width_tier_uses_compact_below_520_points`, `width_tier_uses_medium_from_520_through_900_points`, and `width_tier_normalizes_invalid_widths` in `responsive_layout/tests/ui_tests.rs`.
- [x] Run `cargo +1.100.1 test -p db-pro-ui width_tier`; confirm the new tests fail for missing API.
- [x] Implement and explicitly re-export `WidthTier` and `width_tier`.
- [x] Run `cargo +1.100.1 test -p db-pro-ui width_tier`; confirm all focused tests pass.

## Task 2: FormGrid

**Files:** add `crates/ui/src/components/form/grid.rs`; modify `crates/ui/src/components/form/mod.rs`, `crates/ui/src/components/mod.rs` and `crates/ui/src/lib.rs`; add `crates/ui/src/components/form/tests/grid_tests.rs`.

**Interface:** `form::FormGrid::new(min_field_width: f32)`, `.gap(points: f32)`, `.show<T, I, R>(ui, fields, add_field) -> Vec<R>`. It is fixed to a maximum of two columns and defaults to `FORM_FIELD_GAP`. Implementation delegates column calculation and cell bounds to `ResponsiveGrid`.

- [x] Add `form_grid_uses_one_column_when_two_minimum_fields_do_not_fit`, `form_grid_uses_two_columns_when_minimum_fields_fit`, `form_grid_bounds_partial_last_row`, and `form_grid_normalizes_invalid_widths` in `form/tests/grid_tests.rs`.
- [x] Run `cargo +1.100.1 test -p db-pro-ui form_grid`; confirm tests fail for missing API.
- [x] Implement `FormGrid` and named public exports using `ResponsiveGrid` and `FORM_FIELD_GAP`.
- [x] Run `cargo +1.100.1 test -p db-pro-ui form_grid`; confirm all focused tests pass.
- [x] Re-read FormGrid API and diff before proceeding to action-row work.

## Task 3: ActionRow policy

**Files:** add `crates/ui/src/components/chrome/action_row.rs`, `chrome/tests/action_row_tests.rs`; modify `chrome/mod.rs`, `crates/ui/src/components/mod.rs`, `crates/ui/src/lib.rs`; update Gallery action-row specimen.

**Interface:** `ActionRowWidths { context, input, primary, secondary, overflow_trigger, gap: f32 }`; `ActionRowMetrics { context_wraps, input_wraps, primary_wraps, secondary_overflow }`; `action_row_metrics(available_width: f32, widths: ActionRowWidths) -> ActionRowMetrics`. Resolution first moves secondary actions into the caller-owned overflow, then wraps input, then context; primary actions are wrapped when they cannot fit, never hidden. The helper is pure; callers use the returned decisions with existing Toolbar/Menu/Button components.

- [x] Add `action_row_keeps_all_groups_inline_when_width_fits`, `action_row_overflows_secondary_before_wrapping_inputs`, `action_row_wraps_context_before_primary_actions`, and `action_row_never_hides_primary_actions` in `chrome/tests/action_row_tests.rs`.
- [x] Run `cargo +1.100.1 test -p db-pro-ui action_row_`; confirm tests fail for missing API.
- [x] Implement the pure width decision with normalized finite widths and token gap defaults; do not duplicate button/menu rendering.
- [x] Run `cargo +1.100.1 test -p db-pro-ui action_row_`; confirm all focused tests pass.
- [x] Verify returned decisions preserve semantic order and never put primary actions into overflow; run focused Gallery tests.

## Task 4: Split-panel policy

**Files:** add `crates/ui/src/components/responsive_layout/panel.rs` and `responsive_layout/tests/panel_tests.rs`; modify `responsive_layout/mod.rs`, `crates/ui/src/components/mod.rs`, `crates/ui/src/lib.rs`, and responsive-layout API docs.

**Interface:** `PanelPolicy::new(primary_min_width: f32, panel_min_width: f32)`, `.max_panel_fraction(f32)`, `.resolve(available_width: f32, requested_visible: bool) -> PanelMetrics`. `PanelMetrics` includes `presentation: PanelPresentation::{Inline, Collapsed, Overlay}`, `primary_width`, and `panel_width`. Choose Inline only when both configured minimums fit and the max fraction is respected; otherwise choose Overlay when a panel at its configured minimum fits within the max fraction; otherwise choose Collapsed. A hidden panel always resolves to Collapsed. Caller retains state/persistence.

- [x] Add `panel_policy_uses_inline_when_both_minimums_fit`, `panel_policy_respects_maximum_fraction`, `panel_policy_uses_overlay_when_inline_does_not_fit`, `panel_policy_collapses_when_overlay_minimum_does_not_fit`, and `panel_policy_normalizes_invalid_widths` in `responsive_layout/tests/panel_tests.rs`.
- [x] Run `cargo +1.100.1 test -p db-pro-ui panel_policy`; confirm tests fail for missing API.
- [x] Implement pure deterministic resolution; do not own feature state or persistence.
- [x] Run `cargo +1.100.1 test -p db-pro-ui panel_policy`; confirm all focused tests pass.
- [x] Re-read the policy API and diff before MetadataText work.

## Task 5: MetadataText

**Files:** add `crates/ui/src/components/metadata_text/` with `ui.rs`, `mod.rs`, and `tests/ui_tests.rs`; export in `components/mod.rs` and `crates/ui/src/lib.rs`.

**Interface:** `MetadataText::new(text, theme).max_width(points).show(ui) -> Response`. Measure with `tokens::font_body()`, truncate by rendered width with an ellipsis, retain the full source string as the semantic label, and show existing `Tooltip` with the full value only when truncated. Do not add copy behavior in this slice; callers can compose existing copy actions where required.

- [x] Add `metadata_text_preserves_full_string_in_tooltip_when_truncated`, `metadata_text_keeps_short_strings_unchanged`, `metadata_text_truncates_unicode_without_splitting`, and `metadata_text_respects_max_width` in `metadata_text/tests/ui_tests.rs`.
- [x] Run `cargo +1.100.1 test -p db-pro-ui metadata_text`; confirm tests fail for missing API.
- [x] Implement semantic label response and full-value tooltip using existing theme/Tooltip components.
- [x] Run `cargo +1.100.1 test -p db-pro-ui metadata_text`; confirm all focused tests pass.
- [x] Re-read MetadataText API and diff before Gallery integration.

## Task 6: Gallery integration and verification

**Files:** modify `crates/app/src/component_gallery/component_gallery_surfaces.rs` and `crates/app/src/component_gallery/tests/component_gallery_view_tests.rs`; modify `crates/native-app/src/capture.rs` only if a dedicated capture fixture is required.

- [x] Ensure each primitive has compact/medium/wide specimens and light/dark theme selection.
- [x] Run `bash scripts/check-ui-architecture.sh`.
- [x] Run `cargo +1.100.1 fmt --all -- --check`.
- [x] Run UI/app checks, focused component tests, full `db-pro-ui` tests and Gallery tests.
- [x] Run `cargo +1.100.1 build --release --locked -p db-pro-native`.
- [ ] Capture Gallery at exact 1280×800, 1440×900 and 1920×1080 in light/dark and inspect compact, helper/error and empty specimens. Current host caps taller captures at 838 logical points; exact-height acceptance remains pending.
- [x] Re-read diff, update lifecycle docs and evidence handoff.
