# Verification — NL-to-SQL Draft Review (screen 19)

## Gates

| Gate | Result |
|---|---|
| `cargo +nightly fmt --all -- --check` | Pass (clean after `cargo +nightly fmt --all`) |
| `cargo check -p db-pro-gpui` | Pass |
| `cargo clippy -p db-pro-gpui --all-targets -- -D warnings` | Pass, 0 warnings |
| `cargo test -p db-pro-gpui --bins` | 478 passed, 0 failed (includes the `style_guard_tests` that reject hard-coded colors — the new draft card uses only existing theme tokens) |
| `cargo test --workspace --no-fail-fast` | Pass, every package `ok` (1 pre-existing `#[ignore]`d test, no failures) |
| `python3 tools/cc-scan.py <changed files> --fail-on error` | Pass, 100/100, 0 findings after wrapping one long line |

## Runtime evidence

Built `db-pro-gpui` (debug) from this branch. Installed missing system
dependencies in this container (`libxkbcommon-dev`, `libxkbcommon-x11-dev`
for linking; `mesa-vulkan-drivers` for the lavapipe software Vulkan ICD).
Rather than stand up a real OpenAI/Groq-compatible stub server to drive a
genuine tool-call round trip just to reach this one confirmation card (a
multi-step `function_call` → `function_call_output` → `function_call`
protocol dance), added a deterministic capture state
(`DB_PRO_CAPTURE_STATE=agent_patch_draft`, see PLAN.md) and drove it
headless under Xvfb with the project's existing
`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
LIBGL_ALWAYS_SOFTWARE=1` recipe.

Screenshots in `screenshots/` (dark mode only — see Gaps):

- `draft-review-dark-1280x900.png` — the draft card at 1280×900: original
  query, the editable "AI-generated SQL draft (editable · not executed)"
  textarea with a "Not run" tag, the execution-guard sentence, and
  "Insert into editor" / "Discard" buttons.
- `draft-review-dark-1920x1080.png` — same card at 1920×1080.

### Gaps (honest limitations, not claimed as done)

- Only dark mode was captured. There is no `DB_PRO_THEME` env var (I
  guessed one and it had no effect); the in-app theme toggle needs a real
  click, which this capture path does not drive. Same limitation already
  recorded for screen 17 (`/screen-17-sessions-locks.md`).
- 1440×900 was not captured separately (1280×900 and 1920×1080 were).
- "Insert into editor" and "Discard" were verified by code reading
  (`open_sql`/`confirm_action` call sites) and by the fact the card renders
  correctly end-to-end up to the button row, not by an interactive click
  under Xvfb (no `xdotool` available in this container; only `Xvfb` +
  ImageMagick `import`/`convert` were installed). The underlying
  `open_sql`/`confirm_action` functions themselves are exercised by
  existing passing tests and by every prior screen that already uses them.
- The exact real-provider round trip (a genuine OpenAI/Groq tool call
  proposing a patch) was not exercised; only the UI's handling of an
  already-pending `ApplyPatch` confirmation was. This mirrors the existing,
  already-documented gap for AI Fill (`/screen-5-bulk-edit.md`: "Not
  verified: AI Fill against a real provider").
