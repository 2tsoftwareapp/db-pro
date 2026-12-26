# Verification — Data source catalog keyboard navigation (screen 22)

## Scope

Screen 22 in `docs/../stitch-ui/SCREENS.md`'s plan ("Data source catalog", Stitch
design 60) found the searchable/grouped catalog dialog already built (landed as
part of the screen 1 app-shell redesign). The remaining gap against the design:
the search box behaves like a command palette (arrow keys move a highlighted
result, Enter picks it), which the catalog did not support.

## Automated checks

- `cargo +nightly fmt --all -- --check` — pass
- `cargo clippy --workspace --all-targets -- -D warnings` (scoped to `db-pro-gpui`) — pass
- `cargo test -p db-pro-gpui --bins` — 553 passed, 0 failed
- `python3 tools/cc-scan.py <changed files>` — 100/100, 0 findings

## Runtime verification (Linux, Xvfb + lavapipe, headless)

Driven with real input (`xdotool`), not state-seeded screenshots, so the
keyboard path is exercised end to end:

1. `01-catalog-default.png` — opened the "+ New Data Source" dialog by clicking
   the Welcome screen's button; catalog renders unchanged (no regression).
2. `02-keyboard-highlight-sqlite.png` — clicked into the catalog's search box,
   pressed Down twice: SQLite gets the new highlight ring while PostgreSQL
   (unchanged) stays the active/selected driver. Confirms the cursor and the
   active-driver selection are visually distinct.
3. `03-enter-switches-to-sqlite.png` — same sequence plus Enter: the active
   driver switches to SQLite and the detail pane rebuilds SQLite's fields
   (file path + Browse), proving Enter reuses the same `switch_driver()` path
   a row click uses.

## Known limitations / not done

- Not tested on macOS/Windows, light theme, or at 1440x900/1920x1080 — this is
  a small, additive keyboard-only change to an already-shipped dialog, not a
  new screen; the existing catalog's own visual verification already covers
  those surfaces.
- The cursor is clamped into bounds on every Up/Down/Enter rather than reset to
  row 0 on every keystroke while typing in the search box (no change-event
  subscription was wired for the filter input). In practice this means the
  cursor doesn't always jump back to the top result as you type — it only
  self-corrects once it would otherwise point past the end of the filtered
  list. Worth a follow-up if real usage shows this is confusing.
