# Agent evidence — sửa P1 table-copy Replace

## 1. Claim

| Field | Value |
|---|---|
| Agent identity | Codex — implementation |
| Issue(s) | P1 trong `docs/release/2026-12-09-feature-ui-ux-review.md` |
| Task state | In Progress |
| Baseline SHA | `8823bf3172fd4e869342ced7e6db6a7db8773bbd` |
| Branch / PR | `main`; chưa commit, chưa mở PR |
| Scope interpretation | Tiếp tục phần code bị bỏ dở: bảo toàn hàng đích khi table-copy Replace; thêm regression tests. |
| Out of scope | Chưa sửa năm P2 UI/UX; chưa qualify release/cutover. |

## 2. Progress checkpoint

- Baseline có DELETE/INSERT trên hàng conflict. Working tree thay bằng UPDATE parameterized, giữ conflict key và cột ngoài projection; UPDATE phải ảnh hưởng đúng một hàng.
- Core: 609 pass; SQLite: 4 pass; PostgreSQL: 2 pass. Không có fail trong các suite này.
- Workspace tests: 2827 pass / 0 fail / 104 ignored, exit 0; workspace check pass; clippy fail do lint baseline (xem §4).
- Còn mở: independent review, UI end-to-end, năm P2 và lỗi clippy nền.
- Không chỉnh báo cáo review lịch sử hoặc coi self-review là approval độc lập.

## 3. Implementation handoff / review request

| Field | Value |
|---|---|
| Exact SHA | Baseline `8823bf3172fd4e869342ced7e6db6a7db8773bbd` + các working-tree blob bên dưới |
| Commit list | Chưa có commit mới |
| File / surface inventory | `crates/core/src/application/table_copy.rs`: UPDATE thay DELETE/INSERT; `crates/core/src/application/tests/table_copy_tests.rs`: SQL/parameter ordering, composite/non-leading key, collation, key-only, failed update; `crates/infrastructure/tests/table_copy_integrity.rs`: preservation, cascade, row guards và rollback; `crates/app/src/tools/tests/transfer_harness_view_tests.rs`: cập nhật kỳ vọng Replace và kiểm tra cặp SQL/params; plan checklist/findings/verification: tiến độ thực tế. |
| Acceptance mapping | Giữ target-only columns/children → SQLite/PostgreSQL connector tests; giữ collation key → SQLite; zero/multi-row guard rollback cả batch → SQLite race test; SQL key/placeholder ordering → core unit tests. |
| Commands and counts | Xem danh sách bên dưới và `VERIFICATION.md`. |
| CI run IDs / status | Chưa có GitHub run |
| Known limitations | Chưa có UI runtime hoặc independent review; PostgreSQL zero/multi-row race, MySQL/SQL Server/Oracle chưa chạy trong lượt này. |
| Migrations / config implications | Không migration; không đổi config persisted; dùng PostgreSQL fixture tạm, không thay cấu hình server hiện có. |
| Out-of-scope changes | Giữ nguyên CI/status/review files có sẵn trước lượt này; không sửa UI. |

Working-tree blobs (tính bằng `git hash-object`):

- `crates/core/src/application/table_copy.rs`: `90ef65aa6ef32a6b6ffc56b8a182e4aea6c3566a`.
- `crates/core/src/application/tests/table_copy_tests.rs`: `7e9cc3572c45b9daa3652da07d4da1829ef002a2`.
- `crates/infrastructure/tests/table_copy_integrity.rs`: `518db8f8964ba54ae947932e2b36ac1cf4569fcb`.
- `crates/app/src/tools/tests/transfer_harness_view_tests.rs`: `54cbb947d6beed434441d83000c931297fd928cd`.

Lệnh đã chạy:

- `cargo +1.100.1 test --locked -p db-pro-core --lib table_copy`: exit 0, 13 pass / 0 fail / 0 ignored.
- `cargo +1.100.1 test --locked -p db-pro-core --lib`: exit 0, 609 pass / 0 fail / 0 ignored.
- `cargo +1.100.1 test --locked -p db-pro-infrastructure --test table_copy_integrity sqlite_`: exit 0, 4 pass / 0 fail / 0 ignored.
- `DATABASE_URL=postgres://postgres@127.0.0.1:55439/postgres target-build/debug/build/db-pro-infrastructure/ae9068443f06517c/out/table_copy_integrity-ae9068443f06517c postgres_copy_ --ignored`: exit 0, 2 pass / 0 fail / 0 ignored; test binary từ lệnh cargo ngay trên. Lệnh cargo tương ứng bị ngắt khi chờ package-cache lock; không báo cargo invocation đó pass.
- `cargo +1.100.1 check --workspace --locked`: exit 0.
- `cargo +1.100.1 test --workspace --locked`: lượt cuối exit 0, 2827 pass / 0 fail / 104 ignored.
- `cargo +1.100.1 clippy --workspace --all-targets --locked -- -D warnings`: exit 101, lint baseline như §4.
- `cargo +nightly fmt --all -- --check`: exit 0.
- `git diff --check`: exit 0.
- `actionlint .github/workflows/ci.yml`: exit 0.
- Clean-code ratchet: 15 pass / 1 warning / 0 fail; canonical source scan: 0 error / 2 warning. Cảnh báo ở hàm `copy_tables` có sẵn tại baseline, không sửa ngoài phạm vi.

## 4. Review outcome

Chưa có independent review cho bản sửa này; không tuyên bố `ACCEPT`. P1 baseline đã có bản sửa và automated/provider evidence, còn gate review/UI runtime. Năm P2 sản phẩm vẫn mở. Workspace check pass (exit 0); clippy fail (exit 101) ở `crates/ui/src/components/metadata_text/ui.rs:81` với `manual_div_ceil`, đã đối chiếu cùng dòng tồn tại tại baseline SHA; không thuộc diff table-copy. Workspace test chạy lại sau sửa assertion app: exit 0, 2827 pass / 0 fail / 104 ignored. Lượt đầu có một assertion app còn kỳ vọng DELETE; đã sửa và suite app pass 825/825.

## 5. Research / audit handoff

- Source date: 2026-12-09.
- References: baseline SHA và các blob ở §3; report review, plan và verification trong cùng thư mục.
- Factual findings: Replace cũ DELETE/reinsert; UPDATE mới giữ cột không copy và khóa đích; tests connector thật xác minh trên SQLite và PostgreSQL riêng.
- Inference: không coi provider tests là UI runtime evidence.
- Decision: giữ binary/native transition và trạng thái IMPLEMENTING; không đóng toàn plan.
- Unresolved questions: các gate/UI/independent review còn mở.
- Downstream tasks: năm P2 của plan và qualification.

## 6. Tổng kết

Đã tiếp tục sửa code P1 thay vì chỉ để lại kế hoạch: Replace dùng UPDATE, giữ dữ liệu riêng/cascade ở bảng đích, có tests regression và provider evidence. Các P2 UI/UX, independent review và UI/runtime qualification chưa hoàn tất; chưa commit hoặc phát hành.
