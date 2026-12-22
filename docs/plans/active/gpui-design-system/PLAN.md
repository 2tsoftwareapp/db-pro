# GPUI design system core

State: REVIEW

## Goal
One source for sizes and colors in `crates/gpui-app`, matching the Stitch project
12872578328774344113 (neutral surfaces, 1px borders, 4-6px radii, blue `#2563EB` accent),
with a pilot on the query workspace.

## Decisions
- Accent follows the Stitch screens and `tailwind.config.js` (blue), not the monochrome
  primary in Stitch `DESIGN.md`. Approved by the owner.
- Product name stays DB Pro. No new features from the Stitch screens.
- Geist fonts are not bundled in this change.

## Work
1. Tokens: radii in `crates/design-tokens`.
2. Themes: neutral light/dark in `app/theme.rs`; `IslandsPalette` derives from theme roles.
3. Shared empty state in `gpui-app/src/ui.rs`; Kit already covers toolbar, badge and tabs.
4. Pilot: query workspace.
5. Guardrail test against new hard-coded colors and sizes.

## Non-goals
Migrating other screens; runtime, protocol or database behavior.

## Provider impact
None for PostgreSQL or SQLite: presentation only.
