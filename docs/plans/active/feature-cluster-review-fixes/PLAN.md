# Sửa các finding review 2026-11-26

State: REVIEW
Baseline: `fcc8f3605e4d0cf173d660bc79707ef683fae0ca`.
Branch: main theo override của owner; không dùng worktree.
Nguồn: `docs/release/2026-11-26-feature-cluster-review.md`, R1–R7. Owner đã yêu cầu triển khai toàn bộ.

## Phạm vi và tiêu chí chấp nhận

1. R1: Run-all lower/mixed-case chọn result-set route đúng trên PostgreSQL/SQLite, gồm WITH/RETURNING.
2. R2: Format luôn refresh analysis/search trước khi resolver chọn SQL; caret ở câu thứ hai không lấy câu đầu.
3. R3: Array PostgreSQL không gây lỗi query/mất shape/giá trị; class chưa hỗ trợ giữ byte-exact read-only fallback hiện có.
4. R4: JSON parameter đi qua encoder/wire type nhất quán, server đọc đúng JSON/JSONB.
5. R5: SELECT đổi default read-only không mở đường cho SELECT function ghi dữ liệu ở query sau.
6. R6: History che escape/dollar-quoted credential và mọi DSN password occurrence, kiểm tra payload thực lưu.
7. R7: Raw CSV chỉ bỏ formula guard; vẫn quote delimiter/newline/quote và round-trip qua parser.

## Trình tự

- Thêm regression test, quan sát fail trước khi sửa từng cụm.
- Sửa helper editor/routing/CSV và kiểm tra target tests.
- Sửa provider/readonly/redaction, kiểm tra provider fixture tạm độc lập.
- Chạy fmt/check/clippy/test/release build, source review, runtime capture editor/results; ghi rõ gate tồn tại từ baseline.

Không thêm array decoder mới, không đổi giao diện/theme, không migration dữ liệu người dùng, không tự động publish/merge hoặc xóa evidence cũ. Không chỉnh memory.
