# Checklist

- [x] Read audit recommendation, memory, architecture, and current form/dialog paths.
- [x] Move general and server credential rows to local-width `FormGrid` layout.
- [x] Keep SQLite Browse reachable in compact width.
- [x] Move SSL certificate and SSH tunnel rows to local-width `FormGrid` layout; stack Cloud preset Apply when compact.
- [x] Add focused layout regression coverage for two- and four-cell rows.
- [x] Run focused tests, app check, capture build, formatting, UI architecture and locked native release build.
- [x] Capture and inspect compact 480×800 light/dark plus standard 1280×800 normal/loading/error light/dark.
- [ ] Capture and inspect exact 1440×900 and 1920×1080 viewports in both themes.
- [ ] Capture and inspect advanced SSL/SSH panels at compact and standard widths in both themes; current 480×800 automatic capture only shows the top of the dialog.
- [x] Review diff and complete evidence handoff; retain `RUNTIME_VERIFY` until advanced-panel and exact viewport gates are met.
