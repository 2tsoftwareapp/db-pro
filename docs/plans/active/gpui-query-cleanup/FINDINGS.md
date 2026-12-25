# Findings

P0 = 0, P1 = 0 (self review).

- P2: `render_rail_item` is still over 70 lines; the app shell branch rewrites it.
- P2: `AGENTS.md` and `RULES.md` still mention `crates/ui`, `db-pro-native` and `.skills/`, which no longer exist.
- Choosing an item in the "More query actions" menu now always redraws; before, the three SQL file items decided that themselves.
