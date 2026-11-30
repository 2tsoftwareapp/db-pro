# Checklist

- [x] Chốt baseline và đọc review/caller/tests.
- [x] R1 lower/mixed-case routing: red → green.
- [x] R2 format analysis/search: red → green.
- [x] R3 array byte-exact fallback: live red → green.
- [x] R4 JSON wire encoding: live red → green.
- [x] R5 readonly transaction: live red → green.
- [x] R6 history credential masking: red → green + lưu meta thực.
- [x] R7 raw CSV escaping: red → green + parser round-trip.
- [x] PostgreSQL/SQLite được kiểm tra riêng; MySQL/SQL Server ghi rõ phạm vi.
- [x] fmt/check/clippy/test/release build và UI architecture đã chạy; `fmt --all` còn fail baseline ngoài phạm vi, ghi trong VERIFICATION.
- [x] Runtime visual evidence cho editor/results đã capture ở hai theme và ba viewport; matrix phát hiện hạn chế/defect baseline về data rows, ghi trong FINDINGS.
- [x] Review diff/security/perf và evidence handoff.
