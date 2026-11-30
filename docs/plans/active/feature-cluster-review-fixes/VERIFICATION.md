# Verification

Baseline: `fcc8f3605e4d0cf173d660bc79707ef683fae0ca`.
Implementation hiện là **working tree chưa commit** trên baseline đó. Digest của tracked diff source/contract tại thời điểm verify: `sha256(git diff HEAD -- '*.rs' docs/release/provider-value-contract.md) = 2def9942fab3891ae44f2982079f2fefee00ec1c0df9e4e1dec56a6efcbf4ef7`; file test mới `crates/infrastructure/tests/review_regressions.rs` có sha256 `b686b94970ddb2f2a9b60d050ac487cc0eb2f879d8a0a21035c017666b82e0a4`.

Log của lượt sửa: `/tmp/db-pro-fixes-20261126/` (local). Provider fixture dùng PostgreSQL 18.6 disposable loopback `127.0.0.1:55441` và SQLite memory/temp; không dùng database người dùng. Cluster disposable đã stop (`pg_ctl` exit 0; status sau stop exit 3, no server running).

## Red → green theo finding

| Finding | Red evidence | Green evidence cuối |
|---|---|---|
| R1 | `red-r1.log` | `green-r1.log`: 1 passed / 0 failed; workspace + live PG regression |
| R2 | `red-r2-repeat.log` | `green-app.log` / `app-review-tests-latest.log`: 5 passed / 0 failed |
| R3 | review evidence `provider_repro.log`; decoder test cũ giả payload | `review-regressions-live-final.log`: live array cases pass |
| R4 | `json_history_repro.log` / review evidence | `review-regressions-live-final.log`: JSON và JSONB parameter pass |
| R5 | `red-r5-session.log`, `provider_repro_b.log` | `review-regressions-live-final.log`: hidden INSERT bị reject, transaction caller vẫn mở |
| R6 | `red-r6*.log`, `service_repro.log` | `core-review-tests-latest.log`: 7 passed / 0 failed; live meta-store regression pass |
| R7 | review CSV finding | clipboard parser round-trip trong workspace test |

## Commands đã chạy ở implementation cuối

| Gate / command | Kết quả |
|---|---|
| `cargo +nightly fmt --all -- --check` | **FAIL inherited baseline, 44 files** (`fmt-all.log`); các Rust file trong diff pass rustfmt scoped (`rustfmt-scoped-check-after.log`, exit 0) |
| `git diff --check HEAD` | PASS exit 0 |
| `cargo check --workspace --locked` | PASS exit 0 (`cargo-check.log`) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS exit 0 (`clippy-final.log`) |
| `cargo test --workspace --locked` | PASS exit 0 — 28 suites, **2481 passed / 0 failed / 78 ignored** (`tests-workspace.log`) |
| `DB_PRO_REVIEW_PG_PORT=55441 cargo test --locked -p db-pro-infrastructure --test review_regressions -- --ignored --test-threads=1` | PASS exit 0 — **6 passed / 0 failed / 1 filtered out** (`review-regressions-live-final.log`) |
| `cargo test --locked -p db-pro-infrastructure --test review_regressions` (SQLite/non-ignored path) | PASS — 1 passed / 0 failed / 6 ignored (`review-regressions-sqlite.log`) |
| `DATABASE_URL=postgres://reviewer@127.0.0.1:55441/postgres cargo test --locked -p db-pro-infrastructure --test pg_integration pg_query_decodes_structured_and_binary_value_classes -- --ignored --exact` | PASS exit 0 — 1 passed |
| same cho `pg_decoder_matrix_covers_every_value_class` | PASS exit 0 — 1 passed |
| `cargo build --release --locked -p db-pro-native` | PASS exit 0 (`release-build.log`) |
| `cargo build --locked -p db-pro-native --features capture` | PASS exit 0 (`build-capture-final.log`) |
| `scripts/check-ui-architecture.sh` | PASS (`ui-rules.log`) |
| `bash .skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` | PASS theo gate: 13 pass / 3 warning groups / 0 fail (`clean-code-diff.log`); warnings chủ yếu function/file length kế thừa và connector clone count |
| `python3 tools/cc-scan.py <changed Rust files>` | Report score 80/100 với error heuristic trên `format_whole_document` và `scan_with_statement` (`cc-scan.log`); gate diff ratchet ở trên là pass, không regenerate baseline |
| `bash .skills/perf-audit/scripts/perf-scan.sh` | PASS partial exit 0 — release build, binary size 33.7MB < 50MB, cargo check/clippy pass; benchmarks/ER/runtime DB perf not executed (`perf-scan.log`) |

## Provider matrix

| Provider/surface | Evidence sau fix | Giới hạn |
|---|---|---|
| PostgreSQL disposable 18.6 | R1/R3/R4/R5/R6 live regression 6/6 pass; structured/decoder matrix live pass | Không chạy full `pg_integration` matrix; fixture đã stop |
| SQLite | R1 service regression pass; workspace integration SQLite pass | Không có GUI UAT thực; SQLite không có JSONB/binary-array wire path của PostgreSQL |
| MySQL | n/a — không thay đổi provider path, không chạy live | Không suy luận từ PostgreSQL |
| SQL Server | n/a — không thay đổi provider path, không chạy live | Không suy luận từ PostgreSQL |
| Native GUI capture | 12/12 PNG trong `screenshots/`: Query empty + Results normal, dark/light, 1280×800/1440×900/1920×1080 | Results captures thiếu data rows trong frame — xem FINDINGS; không claim grid clean. 1920×1080 bị host clamp logical height |

## Runtime visual evidence

Command shape:

```bash
DB_PRO_DATA_DIR=/tmp/db-pro-fixes-20261126/capture-data \
DB_PRO_DISABLE_KEYRING=1 \
DB_PRO_WINDOW_SIZE=<WxH> \
DB_PRO_CAPTURE_TO=docs/plans/active/feature-cluster-review-fixes/screenshots/<name>.png \
DB_PRO_CAPTURE_QUERY=1 ./target/debug/db-pro-native
```

Results dùng `DB_PRO_CAPTURE_RESULTS=1`; light dùng `DB_PRO_CAPTURE_QUERY_LIGHT=1` hoặc `DB_PRO_CAPTURE_RESULTS_LIGHT=1`.

Artifacts:

- `screenshots/query-empty-{dark,light}-1280x800.png`
- `screenshots/query-empty-{dark,light}-1440x900.png`
- `screenshots/query-empty-{dark,light}-1920x1080.png`
- `screenshots/results-normal-{dark,light}-1280x800.png`
- `screenshots/results-normal-{dark,light}-1440x900.png`
- `screenshots/results-normal-{dark,light}-1920x1080.png`

Visual inspection: Query editor render ổn trong dark/light, hierarchy và editor chrome không có regression rõ do đợt fix. Results surface hiển thị output dock, toolbar Export/Copy as và header cột, nhưng không hiển thị data rows; vì diff không chạm row renderer, hạn chế này được ghi là khả nghi baseline/timing ngoài phạm vi thay vì bị che giấu.

## Review tự đánh giá

- Security: R5 đóng bypass `SELECT set_config` trên đường query autocommit bằng `BEGIN READ ONLY` + rollback; caller transaction dùng `SET TRANSACTION READ ONLY`. R6 che nhiều occurrence và literal forms đã nêu. Redactor vẫn là heuristic deterministic, không phải full SQL secret scanner.
- Correctness: R3 chọn fallback byte-exact/read-only đúng hướng review cho class chưa hỗ trợ; không còn decoder array tự parse binary sai shape/element type.
- Compatibility: JSON/JSONB decode contract đổi thành exact server text trong `docs/release/provider-value-contract.md`; column type vẫn giữ JSON identity cho mutation qua declared type.
- Scope: không sửa array decoder mới, không migration, không MySQL/SQL Server provider code, không commit/push.
