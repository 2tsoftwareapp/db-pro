# Findings

Baseline `fcc8f3605e4d0cf173d660bc79707ef683fae0ca`: R1/R2/R3/R4 regression P1, R5/R6 inherited P1, R7 regression P2 từ báo cáo review.

## Trạng thái sau implementation trong working tree chưa commit

| Finding | Trạng thái | Evidence chính |
|---|---|---|
| R1 lower/mixed-case routing | Đã sửa | `review_r1_result_routing_is_case_insensitive`; live PG `review_r1_pg_run_all_returns_lowercase_result_sets`; SQLite `review_r1_sqlite_run_all_returns_lowercase_result_sets` |
| R2 format stale analysis/search | Đã sửa | `review_r2_format_refreshes_the_statement_that_run_resolves`, `review_r2_format_keeps_a_repeated_keyword_in_its_statement` |
| R3 PostgreSQL array decode | Đã sửa theo fallback được review cho phép | live `review_r3_arrays_preserve_binary_bytes_without_failing_the_row`; arrays nhị phân giữ `CellValue::Bytes` byte-exact/read-only thay vì decoder shape sai |
| R4 JSON parameter wire format | Đã sửa | live `review_r4_json_parameters_use_the_matching_wire_encoder` cho cả cast `json` và `jsonb` |
| R5 readonly bypass qua `set_config` | Đã sửa cho đường query | live `review_r5_readonly_survives_default_changes_on_the_same_backend`, `review_r5_readonly_queries_keep_the_callers_transaction_open` |
| R6 history plaintext credential | Đã sửa theo các dạng đã review | unit redaction + live meta-store `review_r6_history_persists_only_redacted_credentials` |
| R7 CSV clipboard quoting | Đã sửa | `review_r7_copied_csv_round_trips_headers_and_multiline_values` round-trip qua `DelimitedFileSource` |

## Gate debt / evidence riêng

- `cargo +nightly fmt --all -- --check` vẫn **FAIL inherited baseline**: nhiều file ngoài diff chưa đúng rustfmt. Các Rust file trong diff đã pass rustfmt scoped; không format mù toàn workspace vì sẽ mở rộng diff ngoài phạm vi.
- Runtime capture matrix 12/12 tạo PNG thành công, nhưng capture Results chỉ cho thấy toolbar/header; data rows không xuất hiện trong frame. Diff R1–R7 không chạm renderer rows (`result_grid_body_view.rs`, `result_grid_row_view.rs`), nên đây là **khả nghi defect baseline/timing ngoài phạm vi**, chưa được quy kết là regression của đợt fix. Không dùng các capture đó để tuyên bố Results grid “clean”.
- Host macOS clamp capture 1920×1080 còn physical 3840×2034 (logical khoảng 1920×1017); 1280×800 và 1440×900 đúng tỉ lệ 2× theo yêu cầu.
- Một số capture Query light có hover/snippet preview do pointer thật của host; đây là nhiễu evidence, không phải thay đổi sản phẩm trong diff.

Formatter tại baseline lỗi; không dùng làm lý do bỏ gate. Chỉ format file trong phạm vi; phần baseline ngoài phạm vi được ghi riêng.
