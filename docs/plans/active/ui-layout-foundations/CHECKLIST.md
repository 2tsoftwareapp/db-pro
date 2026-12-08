# Checklist

- [x] Approved L0–L4 design and implementation scope with the owner.
- [x] Create lifecycle plan, test checklist and evidence handoff.
- [x] Confirm reusable UI primitives and named-export conventions before implementation.
- [x] Implement and test `WidthTier` and `width_tier(available_width)` in `responsive_layout`.
- [x] Implement and test `FormGrid` in the existing form module by composing `ResponsiveGrid`; document min-width and local-width behavior.
- [x] Implement and test `ActionRow` metrics for group layout/priority and caller-owned secondary overflow.
- [x] Implement and test pure `PanelPolicy`/`PanelMetrics` decisions for inline, collapsed and overlay layouts.
- [x] Implement and test `MetadataText` with truncation and full-value tooltip access using existing theme and tooltip primitives.
- [x] Add Gallery specimens for the primitives at compact, medium and wide parent widths in light and dark themes.
- [x] Update public API exports, component docs and Gallery capture support.
- [x] Run focused component tests, UI architecture check, fmt, affected crate check/tests, and locked native release build.
- [ ] Capture and inspect the Gallery at exact 1280×800, 1440×900, 1920×1080 viewports in both themes; include helper/error and empty specimen states. Current host work area caps captured height at 838 logical points for requests taller than 800.
- [x] Review diff and complete `AGENT_EVIDENCE.md`; lifecycle remains `RUNTIME_VERIFY` until exact-height captures are available.
