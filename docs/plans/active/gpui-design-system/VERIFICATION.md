# Verification

Baseline before changes (main, e7f973ec): build ok, gpui-app and design-tokens tests passed (230), clippy -D warnings clean.

After changes (uncommitted):
- `cargo +nightly fmt --all -- --check`, `cargo check --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --workspace`: 1354 passed, 0 failed, 105 ignored.
- One parity assertion changed: input radius is now smaller than card radius (was equal).
- Capture with a temporary `DB_PRO_DATA_DIR`: `query`, `table_preview`, `query_sidebar_empty`,
  dark and light, three sizes. Five of the images were inspected. No empty, loading or error
  panel was visually verified.

Onboarding screen (Stitch "1. Onboarding (Empty State)"), uncommitted:
- Whole welcome screen rebuilt: title bar, explorer, tab strip, content, status bar.
- fmt, check, clippy -D warnings clean; 1357 tests passed.
- Captured `connections` with an empty data dir, dark and light, 1280x800 and 1440x870
  (the display clamps anything larger, so 1920x1080 is not verified).
- Buttons, menus, file picker and URL field were not clicked in the running app.

### Onboarding follow-up: Stitch tokens and scale (2026-12-22, uncommitted on main)

- Design rechecked through the Stitch MCP connector (`file_render` of screen 1 at 1280x870).
- Applied the design's colors to the light and dark theme JSON (affects every screen), a 16px rem
  on the welcome screen only, and side-by-side drivers / quick actions columns.
- Removed code left unused by the change (`render_theme_toggle_button`, `text_page_title`, imports).
- Executed: `cargo +nightly fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`
  (clean), `cargo test --workspace` (1357 passed, 0 failed).
- Captures: empty state, dark and light, at 1280x870 and 1440x870; dark at 1280x800 and light at 1280x800.
- Still open:  1920x1080 and
  1440x900 not captured (display limit); new buttons, menus, file picker and URL field not clicked.


### Bundled fonts (2026-12-22)

- Inter 400/500/600/700 and Geist Mono 400/500 in `crates/gpui-app/assets/fonts` (SIL OFL, licenses
  alongside), cut from the `google/fonts` variable files with `fonttools varLib.instancer`
  (Inter at `opsz=14`). The variable files alone rendered every weight as regular.
- The theme names both families, so the change applies to every screen.

## Screen 2: Create Connection dialog

Gates: `cargo +nightly fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`.

Captured dark and light: General at 1280x800, 1280x870 and 1440x900; SSH / SSL, Options, SQLite and
the connection error state at 1280x870.

Not verified: clicking through the dialog (driver switch, tab switch, Paste URI, Browse, Test, Save),
the 1920x1080 size (the test display clamps windows), and the testing/success states.

### Second pass against the Stitch screens

Rendered the General, SSH / TLS and Options-error screens and aligned surfaces, inputs, chips, row
and tile sizes, driver icons, endpoint strip, TLS badge, error actions and card order. Captured
General, SSH / SSL and Options in dark and light at 1280x870.

Not captured (display was off): the last header height, driver row gap, mono file paths and empty
endpoint text.

### Third pass: measured against the design

Measured the three Stitch pages with their own `tailwind.config.js` in headless Chrome at 1280x870
and applied sizes, line heights, radii, icon sizes and type sizes. Compared 2x crops side by side:
General, SSH / SSL and Options (dark); General also in light. SSH and Options captured before the
checkbox label alignment change.

Gates: fmt, workspace clippy, gpui and design-token tests, cc-scan on the dialog folder.
