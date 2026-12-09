# Checklist

- [x] Read both latest 2026-12-07 UI audit commits and their evidence handoffs.
- [x] Re-read relevant query-connection and UTF-8 project memory; confirm current source against baseline HEAD.
- [x] Fix document-bound query driver, destructive confirmation context, and ER label truncation.
- [x] Fix Agent/catalog, query diagnostic/dialect, and export driver context findings.
- [x] Add focused regression coverage for dispatch, destructive target, Agent context, export dialect; reuse the existing Unicode-boundary unit test.
- [x] Run the app test suite, relevant Unicode test, formatting, app check, UI architecture check, and locked native release capture build.
- [x] Run live PostgreSQL and SQLite runtime checks; capture and inspect both ER diagram themes at exact 1280×800, 1440×900 and 1920×1080 sizes.
- [ ] Complete app-to-runtime query execution end-to-end evidence and capture destructive confirmation in light theme plus loading/error/empty states. PostgreSQL suite was 43/44; the remaining concurrent-index introspection failure is unrelated and recorded in `VERIFICATION.md`.
- [x] Re-read diff and complete the evidence handoff; retain lifecycle at `RUNTIME_VERIFY` for the remaining runtime gates.
