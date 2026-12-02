# Verification — DBX parity và sáu differentiator

Ngày cập nhật: 2026-12-01
Baseline DB Pro: `fcc8f3605e4d0cf173d660bc79707ef683fae0ca`  
Phạm vi hiện tại: các slice `table-copy-integrity`, `source-review` diff/syntax/unified/split viewer + Agent patch confirmation, `plain/custom-restore` security và SEC-02 destructive agent confirmation binding; toàn bộ Wave 0–3 vẫn đang mở.

## 1. RED — tái hiện P1 trước khi sửa

Lệnh:

```bash
cargo test -p db-pro-core table_copy -- --nocapture
```

Kết quả: **4 passed / 2 failed**, exit `101`.

Hai regression quan trọng đã fail đúng hành vi cũ:

- `typed_values_and_null_binary_are_bound_without_text_coercion`: integer, boolean, decimal, binary và NULL bị bind thành `Text`; byte `0xff` trở thành UTF-8 lossy.
- `null_or_duplicate_conflict_keys_are_rejected_before_writing`: NULL key bị chấp nhận và ghi xuống target.

Ngoài ra source audit tại baseline xác nhận cột đầu tiên được suy diễn thành conflict key và không có khóa ghép tường minh.

## 2. GREEN — core và app

| Lệnh | Kết quả | Trạng thái |
|---|---|---|
| `cargo test -p db-pro-core table_copy -- --nocapture` | **8 passed / 0 failed / 568 filtered out** | PASS |
| `cargo test -p db-pro-app chosen_copy -- --nocapture` | **2 passed / 0 failed / 777 filtered out** | PASS |
| `cargo test -p db-pro-core -p db-pro-app` | core **576/0**; app **779/0** | PASS |

Core tests bảo vệ:

- typed `CellValue` → `QueryParam` cho NULL, binary, decimal, boolean, temporal, UUID, JSON và interval;
- key tường minh, key nằm trong selected columns, composite key;
- reject NULL/duplicate source key trước khi ghi;
- Replace dùng đủ predicate của composite key và `max_affected_rows = Some(1)`;
- nhiều table dùng chung một target transaction;
- failure injection giữ nguyên target row cũ khi replacement insert fail.

App tests bảo vệ:

- form giữ state và request truyền `key_columns`;
- key rỗng bị chặn trước khi query database hoặc tạo transfer job.

## 3. Provider runtime

### SQLite — PASS

Lệnh:

```bash
cargo test -p db-pro-infrastructure --test table_copy_integrity -- --nocapture
```

Kết quả: **2 passed / 0 failed / 7 ignored**.

Test `sqlite_copy_preserves_binary_null_and_composite_key_identity` dùng hai connection `:memory:` độc lập và chứng minh:

- hai row cùng `id = 1` nhưng khác `tenant` không bị trộn;
- integer, arbitrary binary và NULL giữ nguyên kiểu;
- Replace xóa đúng composite key `(tenant, id)`.

Test `sqlite_copy_rolls_back_replace_when_insert_fails` chứng minh target row cũ vẫn còn nguyên sau khi Delete thành công nhưng Insert tiếp theo vi phạm CHECK constraint.

### PostgreSQL — PASS

Fixture: container `postgres:17-alpine` tên `dbpro-pg-copy-fixture`, publish trên loopback port `55432`; source/target dùng hai database tạp riêng và bảng `public.orders`. Container được giữ lại để tái chạy, không dùng service PostgreSQL nào ngoài fixture.

Kết quả live cuối: **2 passed / 0 failed / 7 filtered out**.

Test chứng minh trên PostgreSQL thật:

- Boolean, `NUMERIC(20,4)`, `BYTEA`, NULL và `TIMESTAMPTZ` giữ semantics;
- composite Replace không đụng tới row cùng `id` nhưng khác `tenant`;
- hai row được ghi thành công;
- Delete thành công rồi Insert vi phạm CHECK sẽ rollback, giữ nguyên target row cũ.

Lần chạy đầu **FAILED** vì fixture dùng `SET search_path` trên connection rồi thực hiện query ở connection khác; đây là lỗi fixture, không phải lỗi copy. Fixture đã được sửa thành hai database tạm riêng cho source/target.

### MySQL — PASS

Fixture: container `db-pro-mysql-1`, host port `33306`, reference database `dbpro_reference`; mỗi test tạo source database tạm riêng và cleanup sau khi disconnect. Credential chỉ đọc từ container trong biến shell, không in ra log.

Kết quả typed-copy/rollback/engine-guard: **3 passed / 0 failed / 6 filtered out**.

Kết quả metadata-lock proof riêng: **1 passed / 0 failed / 9 filtered out**, hoàn tất trong **2.23s**.

Test `mysql_atomic_target_holds_metadata_lock_until_commit` quan sát `information_schema.PROCESSLIST`: transaction giữ metadata lock sau target validation, `ALTER TABLE ... ENGINE=MyISAM` trên connection khác vào trạng thái `Waiting for table metadata lock` và chỉ hoàn tất sau commit. Test typed copy bao phủ `VARCHAR`, `BIGINT`, `BOOLEAN`, `DECIMAL(20,4)`, `BLOB`, `TEXT`, `TIME(6)` âm/vượt 24 giờ và `TIMESTAMP(6)` UTC. MyISAM bị reject trước khi có write; CHECK failure rollback đúng.

### SQL Server — PASS

Fixture: container `dbpro-mssql-fixture`, host port `1433`, database `dbpro_fixture`; mỗi test tạo source/target database UUID-suffixed và cleanup cả explicit path lẫn RAII fallback.

Kết quả live: **2 passed / 0 failed / 7 filtered out**.

Test chứng minh typed composite Replace với `DATETIME2(7)` và rollback khi CHECK failure. Trong quá trình chạy, source decode của `tiberius::numeric::Numeric` bị lỗi dấu/thập phân cho giá trị âm có scale; mapper đã được sửa để format trực tiếp `value()` + `scale()` thay vì dùng upstream `Display`. Mapper tests: **5 passed / 0 failed / 202 filtered out**.

### Rollback provider-specific

**PASS trên SQLite, PostgreSQL, MySQL và SQL Server.** Mỗi provider đều khiến Delete thành công trước khi Insert tiếp theo vi phạm CHECK constraint, rồi đọc lại target để xác nhận row cũ còn nguyên. Không suy ra kết quả provider này từ provider khác.

## 4. Native UI runtime / visual

### 4.1 `source-review` split viewer — PASS

Evidence: [`evidence/source-review/manifest.json`](evidence/source-review/manifest.json).

- 30 PNG đúng kích thước: 18 normal/hover/active và 12 empty/stale, chia Light/Dark × 1280×800/1440×900/1920×1080.
- Matrix được chụp lại từ binary capture cuối SHA-256 `82e6da4998ec25a5f3e77a8a2f0c6ef4e2c8bd8b4a922c22730da6b04f37c683`; 33 artifact và 15 source-content hash đã được verify.
- Hai interaction sheet, raw pointer metrics và hash/size/pixel-size manifest được giữ lại; mọi 1920×1080 artifact vẫn còn.
- Next-button centers đã xác minh từ geometry: `1220,256`, `1380,256`, `1757,256`. `1701,256` ở 1920 là nhãn `1 / 3`, không phải nút Next.
- Hunk navigation hiển thị `1 / 3`; shared viewport cho thấy hai pane cuộn cùng offset; empty/stale messages đúng. Dòng SQL dài bị cắt tại mép pane ở scroll origin và có horizontal scroll; không có row overlap hay vertical clipping.
- Static viewer không có async loading state; loading evidence là `not applicable`.

### 4.2 Agent patch confirmation — PASS

Evidence: [`evidence/agent-patch-confirmation/manifest.json`](evidence/agent-patch-confirmation/manifest.json).

- 24 PNG đúng kích thước: Light/Dark × 1280×800/1440×900/1920×1080 × away/hover/active/empty.
- Matrix được chụp lại sau refactor fixture cho Clippy và căn cùng binary capture cuối với split-review, SHA-256 `82e6da4998ec25a5f3e77a8a2f0c6ef4e2c8bd8b4a922c22730da6b04f37c683`; 29 artifact và 8 source-content hash đã được verify.
- Hai contact sheet và hai interaction crop sheet (native pixels, enlarge 2×) được duyệt bằng image tool; full-resolution spot check thêm Light 1920 normal và Dark 1920 empty.
- Apply-button center: `631,437` tại 1280/1440; `739,437` tại 1920. Apply rectangle: `573,424–690,452` tại 1280/1440; `681,424–798,452` tại 1920.
- Không thấy pane/text clipping, lệch BEFORE/AFTER, thiếu action hay lỗi empty state. Apply Change/Reject vẫn hiển thị; empty patch hiển thị `No changes to display.`

| Theme / viewport | ROI | Away→hover | Away→active | Hover→active |
|---|---|---:|---:|---:|
| Light 1280×800 | `570,421–693,455` | 3252 | 3252 | 728 |
| Light 1440×900 | `570,421–693,455` | 3252 | 3252 | 727 |
| Light 1920×1080 | `678,421–801,455` | 3251 | 3252 | 726 |
| Dark 1280×800 | `570,421–693,455` | 3155 | 3251 | 734 |
| Dark 1440×900 | `570,421–693,455` | 3155 | 3251 | 734 |
| Dark 1920×1080 | `678,421–801,455` | 3152 | 3251 | 735 |

Metrics chỉ đo ROI của Apply button; transient status text ngoài ROI không được tính. Mọi away/hover và away/active delta đều khác không. Capture dùng `DB_PRO_CAPTURE_REASSERT_SURFACE=1` để async event không chuyển khỏi fixture.

### 4.3 Native transfer form — PASS visual evidence

Evidence: [`evidence/transfers/manifest.json`](evidence/transfers/manifest.json).

- 24 PNG đúng kích thước: form/running/error/success × Light/Dark × 1280×800/1440×900/1920×1080.
- Matrix được chụp từ binary capture SHA-256 `65ef15d57b34ab266e3c7012c89dbba4f94353a184106418cb30b6fdcaeefa24`, sau `cargo build -p db-pro-native --features capture --locked` exit `0`.
- `candidate_sha = null` trong manifest vì implementation vẫn là uncommitted working tree; baseline SHA là `3ef50aa4c1d7b9191552ee0e53f002d746f0deb9`, không phải canonical commit evidence.
- Fixture không gọi provider; nó seed transfer form và job state deterministic. `transfers-running` được thêm để phủ đủ running thay vì suy ra từ error/success.
- Focused regression: `cargo test -p db-pro-app transfer_capture_fixtures_cover_normal_running_error_and_success_without_provider_calls -- --nocapture` → **1 passed / 0 failed**, exit `0`.
- Image inspection spot-check Light/Dark ở 1280×800 và representative 1440×900/1920×1080: source/target/table/columns/key/format/conflict vẫn hiển thị cùng job card; running hiển thị `Copying public.customers`, error hiển thị duplicate-key message, success hiển thị `Copied public.customers`. Job card nằm trong sidebar scrollable nên phần dưới có thể nằm ngoài viewport ở 1280/1440; đây là evidence của trạng thái, không phải interactive UAT.

### 4.4 Agent destructive confirmation — PASS provisional visual evidence

Evidence: [`evidence/agent-destructive-confirmation/manifest.json`](evidence/agent-destructive-confirmation/manifest.json).

- 6 PNG đúng kích thước: destructive confirmation × Light/Dark × 1280×800/1440×900/1920×1080.
- Matrix được chụp lại từ binary capture SHA-256 `1a797bbe817f04002a744463ff7c11260472f824b9b945de77932a0d460d619f`, sau `cargo build -p db-pro-native --features capture --offline --locked` exit `0`.
- `candidate_sha = null` trong manifest vì implementation vẫn là uncommitted working tree; baseline SHA là `3ef50aa4c1d7b9191552ee0e53f002d746f0deb9`, không phải canonical commit evidence.
- Fixture không gọi provider và không execute database operation; nó seed pending destructive confirmation deterministic. Fixture reset query session đã restore trước khi mở document capture, nên evidence không phụ thuộc workspace local hay bị cap 50 tab làm sai surface.
- Image inspection final Light 1280×800 và Dark 1440×900 sau P2 accessibility pass: destructive decision hiện là centered modal thay vì inline card trong sidebar; modal có friendly query/connection/environment/schema/version target rows, destructive-operation overview, exact SQL monospace preview với Copy SQL, irreversible warning, acknowledgement checkbox và Cancel/Execute actions. Execute disabled cho tới khi user acknowledge và target query đang active.
- P2 accessibility hardening thêm keyboard hint rõ (`Esc`, `Tab`, `Space/Enter`), accessible dialog name qua labeled focus anchor, và focus handoff sau resolution: approve đưa focus về query editor còn reject/cancel đưa focus về composer. Thread chỉ còn compact waiting marker; trạng thái là `Waiting for your approval…` thay vì `Thinking…`. Composer input bị disable trong lúc run/approval active và hint nói rõ phải hoàn tất run/approval trước khi gửi prompt khác.
- Cross-tab behavior có unit-level egui evidence: warning yêu cầu mở target tab và action `Open target query`; helper contract giữ Execute disabled khi target chưa active.
- Manifest validation cuối: `manifest_ok artifacts=6 dimensions=exact candidate_sha=null`, exit `0`.

## 5. Static / workspace gates

| Gate | Trạng thái | Ghi chú |
|---|---|---|
| `rustfmt +nightly` trên các file Rust thuộc slice | PASS | Full fmt check không báo diff trong bất kỳ file Rust nào của slice |
| `git diff --check` | PASS | Không có whitespace error |
| `cargo +nightly fmt --all -- --check` | **FAILED — inherited** | 76 diff ở file ngoài slice; không có diff trong file Rust của slice |
| `cargo check --workspace --offline --locked` | PASS tại tree hiện tại | Exit `0` |
| `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` | PASS tại tree hiện tại | Exit `0` |
| `cargo test --workspace --offline --locked` | PASS tại tree hiện tại | **2588 passed / 0 failed / 88 ignored** across 31 test-result suites; doc tests 0/0 |
| `cargo build --release --offline --locked -p db-pro-native` | PASS tại tree hiện tại | Exit `0` |
| `bash scripts/check-ui-architecture.sh` | PASS | `UI architecture boundary: PASS` |
| `bash .skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` | PASS | 10 pass / 0 fail / 6 warning; warning là nợ kích thước/cast/parameter-count/clone-count trong ratchet |
| `python3 tools/cc-scan.py . --fail-on error` | **FAILED — inherited** | 4 errors: `query_dialogs_view.rs`, `safety.rs`, `brackets.rs`; không có error mới trong slice |

Không được chuyển bất kỳ dòng RUNNING/PENDING thành PASS nếu chưa có output và exit code. Kết quả ở tree trước refactor không được dùng làm bằng chứng cho tree hiện tại.

## 6. Source-review model, split viewer và Agent patch

| Lệnh | Kết quả | Trạng thái |
|---|---|---|
| `cargo test -p db-pro-ui diff --locked -- --nocapture` | **64 passed / 0 failed / 749 filtered out** | PASS |
| `cargo test -p db-pro-ui components::diff::split_ui::tests --locked -- --nocapture` | **11 passed / 0 failed / 802 filtered out** | PASS |
| `cargo test -p db-pro-native --features capture --locked capture_pointer_tests -- --nocapture` | **5 passed / 0 failed / 46 filtered out** | PASS |
| `cargo test -p db-pro-app --locked agent_thread_surface_view::tests -- --nocapture` | **2 passed / 0 failed** | PASS |
| `cargo test -p db-pro-app --locked agent_ -- --nocapture` | **32 passed / 0 failed / 749 filtered out** | PASS |
| `cargo clippy -p db-pro-ui --all-targets --locked -- -D warnings` | exit `0` | PASS |
| `cargo check -p db-pro-app --locked` | exit `0` | PASS |
| `cargo build -p db-pro-native --features capture --locked` | exit `0` | PASS |
| `bash scripts/check-ui-architecture.sh` | `UI architecture boundary: PASS` | PASS |

Model cung cấp deterministic Myers unified diff, hunks/context, old↔new line mapping, no-newline handling và stale-base rejection. Split model giữ mỗi original line đúng một lần ở phía áp dụng; context nằm chung row, removed/added runs pair theo index và padding `None`; hunk starts là shared-row offsets. Stale diff không có hunk/row/target.

Syntax spans cho SQL/Rust/JSON/YAML có golden, UTF-8, clipping, malformed-input và short-input tests. SQL dùng whole-source SQL lexer; Rust/JSON/YAML là lightweight review highlighters, không phải full parsers. Unified và split viewers render token-colored `LayoutJob` nhưng giữ exact text và monospace geometry; split Agent patch chọn `ReviewLanguage::Sql` tường minh.

Split viewer dùng một shared horizontal+vertical `components::ScrollArea`, nên structural synchronization thay cho việc copy hai scroll offset. Viewer allocate exact content rectangle, tạo child UI trong bounds và set vertical item spacing `0`; regression đã bắt hai defect thật: small diff từng reserve trọn 360pt row viewport và scrolled parent clip rows. AFTER context dùng `new_line_num`; hunk navigation persist selected hunk + one-shot jump trong egui memory. Empty/stale state có message riêng.

Agent patch preview convert original/proposed qua `build_unified_diff`, hiển thị BEFORE/AFTER, line numbers, markers và `1 / 1`; không còn preview text `- original` / `+ proposed`. Apply Change vẫn emit `Confirm(true)`, Reject emit `Confirm(false)`; `apply_approved_patch` và `apply_to_document` giữ document-id/version/range guards. Unchanged patch render empty state.

Runtime evidence nằm ở hai manifest mục 4. Cả hai manifest đều gắn capture-binary SHA-256 `82e6da4998ec25a5f3e77a8a2f0c6ef4e2c8bd8b4a922c22730da6b04f37c683`, source-content SHA-256, từng PNG SHA-256/byte size/pixel size, pointer/ROI/metrics và kết quả inspection; manifest split-review có 33 artifact/15 source hash, manifest Agent patch có 29 artifact/8 source hash. `candidate_sha = null` vì owner chưa yêu cầu commit; đây là provisional dirty-tree evidence, không phải canonical exact-SHA approval.

## 7. SEC-01 plain PostgreSQL restore

**Provisional dirty-tree evidence (2026-11-30):** chưa có candidate commit SHA vì owner chưa yêu cầu commit. Các kết quả dưới đây không phải canonical SHA evidence và chưa đủ để đóng SEC-01.

### 7.1 Independent review và CVE correction

Independent security review đầu trả **BLOCK / P0**: gate chỉ kiểm tra major nên chấp nhận `psql` 17.0–17.10 và 18.0–18.5. Advisory chính thức xác nhận:

- [CVE-2026-6464](https://www.postgresql.org/support/security/CVE-2026-6464/): affected `psql` có thể xử lý inline COPY data như lệnh khi COPY fail trước khi server yêu cầu input.
- [CVE-2026-18408](https://www.postgresql.org/support/security/CVE-2026-18408/): `\unrestrict` thực hiện backquote expansion trước khi so restriction key.
- [PostgreSQL 17.11 release](https://www.postgresql.org/docs/release/17.11/): fixed release trên nhánh 17; nhánh 18 sửa từ 18.6.

Version gate hiện chỉ nhận 17 minor ≥11, 18 minor ≥6, hoặc 19+; thiếu/unrecognized minor bị reject. Boundary test viết trước bản sửa đã RED (`17.0` vẫn `Ok(())`), sau đó GREEN.

| Lệnh | Kết quả | Trạng thái |
|---|---|---|
| `cargo test -p db-pro-infrastructure --lib backup:: --locked -- --nocapture` | **39 passed / 0 failed / 188 filtered out** | PASS |
| `cargo clippy -p db-pro-infrastructure --all-targets --locked -- -D warnings` | exit `0` | PASS |
| `cargo test -p db-pro-infrastructure --locked` | **297 passed / 0 failed / 86 ignored** across test binaries; doc tests **0/0** | PASS |
| `cargo test -p db-pro-infrastructure --test pg_plain_restore_security -- --ignored --nocapture` | **1 passed / 0 failed / 0 ignored** | PASS real PostgreSQL/psql |
| `rustfmt +nightly --edition 2021 --check` trên sáu file backup/test của slice | exit `0` | PASS |
| `git diff --check` | exit `0` | PASS |
| clean-code scan trên năm file source/test của slice | **97.0/100 grade A; error=0, warning=3, info=0** | PASS với warnings |

Ba warning gồm `pg_dump.rs:291` complexity, `plain_restore.rs:639` complexity và function length; không có clean-code error mới. Full-suite normal run không tính test ignored live restore; test đó được chạy riêng và PASS.

### 7.2 Runtime engine path — PostgreSQL 17.12 / psql 17.12

Fixture: container kiểm soát `dbpro-pg-copy-fixture`, PostgreSQL **17.12**, loopback port **55432**, database `postgres`, user `postgres`. Không dùng service PostgreSQL chưa biết trên cổng 5432. Host không có `psql`; test dùng wrapper tạm `/tmp/db-pro-psql17-bin/psql` gọi image `postgres:17-alpine` (psql 17.12), forward stdin, mount pgpass/canary cùng absolute path và chạy client container với quyền root để lỗi permission không tạo false negative. Credential được đọc trong biến shell, không in/persist; wrapper không chứa credential.

Test chạy qua `PgDumpEngine::restore`, không chỉ validator:

- normal plain script tạo bảng duy nhất và COPY hai row; đọc lại đúng hai row;
- text nguy hiểm nhìn giữa dạng literal `\!` và `\copy ... FROM PROGRAM 'literal data'` được giữ nguyên như data;
- direct `\copy ... TO PROGRAM` bị reject trước khi invoke `psql`, error chứa `psql meta-command`;
- failed COPY theo sau `\unrestrict` có backquoted command không tạo canary; restore trả `Ok` vì `ON_ERROR_STOP` cố tình tắt;
- dynamic `SET standard_conforming_strings = off` và `set_config(..., false)` không làm shell command chạy; không có canary;
- mọi temporary table/file/canary được cleanup.

Giới hạn: chưa chạy real exploit reproduction trên vulnerable 17.10, chưa chạy real 18.6 và chưa có Windows runtime proof. Version boundaries có fake-executable tests; runtime plain thật trong phiên này là PostgreSQL/psql 17.12. Real custom-archive restore 17.12 được ghi riêng ở mục 7.3. Independent re-review đã hoàn tất với ACCEPT WITH P2; regression P2 wiring-order đã PASS. SEC-01 vẫn mở vì thiếu candidate SHA và cleanup/resource-limit gates.

### 7.3 Custom `pg_restore` gate và strict parser — PASS automated / PostgreSQL 17.12 runtime

Inherited SEC-11 P0: custom restore từng invoke `pg_restore` không gate cho crafted non-plain archive (CVE-2026-116314). Gate hiện yêu cầu cùng resolved executable đạt 17 minor ≥12, 18 minor ≥7 hoặc 19+; older major, missing minor, failing `--version`, unrecognized/multiline output và development/prerelease/garbage suffix đều bị reject trước SSH tunnel, pgpass, connection hoặc restore subprocess.

Reviewer độc lập thứ hai phát hiện parser shared còn permissive và trả **BLOCK / P0**. Ba failing tests được thêm trước bản sửa; strict ASCII major/minor parser đạt **13 passed / 0 failed**. Fresh re-review trả **ACCEPT WITH P2**, P0=0/P1=0/P2=1.

| Lệnh | Kết quả | Trạng thái |
|---|---|---|
| `cargo test -p db-pro-infrastructure --lib backup::pg_dump::tests --locked -- --nocapture` | **13 passed / 0 failed** | PASS |
| `cargo test -p db-pro-infrastructure --lib backup::pg_dump::tests::custom_restore_preflight_rejects_old_tool_before_connection_side_effects --locked -- --nocapture` | **1 passed / 0 failed / 226 filtered out** | PASS |
| `cargo test -p db-pro-infrastructure --lib backup:: --locked -- --nocapture` | **39 passed / 0 failed / 188 filtered out** | PASS |
| `cargo clippy -p db-pro-infrastructure --all-targets --locked -- -D warnings` | exit `0` | PASS |
| `cargo test -p db-pro-infrastructure --test pg_custom_restore_security --locked -- --ignored --nocapture` | **1 passed / 0 failed / 0 ignored** | PASS real PostgreSQL 17.12/`pg_restore` 17.12 |

Regression subprocess gọi `PgDumpEngine::restore` thật với fake `pg_restore` 17.11, fake logging `ssh`, `PATH`/`TMPDIR` cô lập. Nó xác nhận tool log chỉ chứa `--version`, SSH không start và pgpass không được tạo. Không mutate global env. Điều này đóng P2 wiring-order trong automated lane; canonical review vẫn cần candidate SHA.

Live custom-archive regression dùng `PgDumpEngine::backup` thật để tạo custom archive từ bảng có integer/text/`numeric(20,4)`/`bytea`, drop bảng, rồi `PgDumpEngine::restore` thật qua `pg_restore` và đọc lại cả bốn giá trị. Kết quả khớp `1`, `custom restore`, `12345.6789`, `00ff`. Command chạy với `PATH=/tmp/db-pro-psql17-bin:$PATH`, fixture loopback 55432 và password chỉ trong biến shell; wrapper mount pgpass read-only và không chứa credential. Test được thêm sau khi parser/wiring-order PASS, nên đóng gap runtime 17.12 chứ không thay thế exploit proof hay runtime 18.7/19.

### 7.4 Restore input limit và spool cleanup — PASS automated / macOS runtime

`RestoreOptions.max_input_bytes` là optional override; `None` dùng `DEFAULT_MAX_RESTORE_INPUT_BYTES` = 8 GiB. Plain restore kiểm tra metadata trước khi tạo spool và đếm byte thực đọc trong lúc copy để bắt file tăng sau metadata check. Custom restore sau version gate copy source vào private spool `0600`, kiểm tra metadata và đếm byte streaming, rồi mới tạo SSH/pgpass/chạy `pg_restore`; child nhận spool path thay vì đường dẫn gốc nên source bị thay/đổi sau copy không còn ảnh hưởng archive được đọc. SQLite kiểm tra metadata trước validation và không đụng target khi vượt limit. Limit áp dụng cho source bytes, không tính prefix `\restrict` do application thêm.

Plain spool được thử unlink ngay sau khi mở trên mọi nền tảng; Unix vốn đã làm vậy, nay Windows cũng đi cùng đường và fail closed nếu không unlink được. Runtime host macOS xác nhận plain spool vẫn đọc/rewind được sau khi path đã bị unlink. Windows mới có compile evidence, chưa có runtime proof. Custom spool phải giữ path để `pg_restore` mở, nên Drop dọn sau subprocess/error; crash-safe cleanup của custom spool vẫn là P2 mở.

| Lệnh | Kết quả | Trạng thái |
|---|---|---|
| `cargo test -p db-pro-infrastructure --lib backup::pg_dump::tests --locked -- --nocapture` | **15 passed / 0 failed / 215 filtered out** | PASS |
| `cargo test -p db-pro-infrastructure --lib backup::sqlite_backup::tests --locked -- --nocapture` | **11 passed / 0 failed / 219 filtered out** | PASS, gồm SQLite filesystem/runtime |
| `cargo test -p db-pro-core backup_service --locked` | **7 passed / 0 failed / 573 filtered out** | PASS |
| `cargo check -p db-pro-native --locked` | exit `0` | PASS |
| `cargo test --workspace --locked` | **2572 passed / 0 failed / 88 ignored** | PASS |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | exit `0` | PASS |
| live `pg_plain_restore_security -- --ignored --nocapture` với canary dir cô lập | **1 passed / 0 failed** | PASS PostgreSQL/psql 17.12 |
| live `pg_custom_restore_security -- --ignored --nocapture` | **1 passed / 0 failed** | PASS PostgreSQL/`pg_restore` 17.12 |
| `rustfmt +nightly --edition 2021 --check` trên các file restore đã đổi và `git diff --check` | exit `0` | PASS |

`translate_cmd.rs` vẫn có một formatting diff kế thừa ở `map_typed_cells`; thay đổi trong slice này chỉ thêm một field nên không reformat ngoài phạm vi. Crash-safe pgpass cleanup và trusted executable/PATH policy vẫn còn mở.

## 8. SEC-02 destructive agent confirmation binding và P1 UX hardening

**Implementation evidence (2026-12-01):** implementation đã được commit trong `e36957bf98f85921cf9fb89b112a07e1e15e52b3` (SEC-02/P1/P2 baseline) và `ca43eaa0278ed3da28cddf0d5c5ab010f25d9c23` (P2 accessibility/keyboard hardening). Các kết quả dưới đây vẫn chưa đủ để đóng canonical SEC-02 vì cần independent security review và các runtime proof còn lại.

Implementation thêm `PendingAgentConfirmation.request_hash` là SHA-256 hex của canonical serialized payload gồm protocol version, session/run/document identity, connection/schema target, document version, tool và toàn bộ `AgentToolInput`. SQL nằm trong input không bị trim, nên whitespace/thứ tự statement là một phần của approval binding. `ConfirmationRequired` mang `request_hash`, `input_fingerprint`, `sql`, `document_version`, `connection_id` và `schema`; app reducer giữ các field đó trong `AgentUiConfirmation`; action confirm gửi hash qua `UiCommand::ContinueAgentRun`; native translation giữ hash vào `RuntimeCommand::ContinueAgentWorkflow`; orchestrator recompute hash từ immutable pending request và reject bằng `ConfirmationMismatch` trước khi execute khi hash không khớp.

`AgentToolInput::Query` hiện không có separate parameter channel; executable input là SQL string. Vì hash serialize toàn bộ input enum, mọi field executable hiện có — không chỉ preview text — đều nằm trong binding. Document version cũng tiếp tục được enforce bằng stale-document guard khi confirm.

Sau audit layout/UX, destructive confirmation không còn là một card hẹp trong Agent sidebar. Decision surface chính là centered modal width 680px. Inline thread chỉ giữ waiting marker. Modal hiển thị target identity theo thứ tự user cần ra quyết định — query title, connection display name, environment/driver/host-or-file/schema và query version — rồi destructive-operation overview, exact SQL, cảnh báo irreversible và acknowledgement checkbox. Execute chỉ enabled khi user đã acknowledge và target query đang active. Nếu target là tab khác, modal hiển thị warning và action `Open target query`; chưa mở đúng target thì Execute vẫn disabled. Cancel/Escape/backdrop đều fail closed thành reject, không bao giờ approve. Composer input bị disable khi run/approval active, Enter không submit trong trạng thái đó, và hint text giải thích phải hoàn tất run/approval hiện tại.

| Lệnh/gate cuối trên tree hiện tại | Kết quả | Trạng thái |
|---|---|---|
| scoped `rustfmt +nightly --edition 2021 --config skip_children=true --check` trên 28 file Rust đã đổi/untracked | exit `0` | PASS |
| `git diff --check` | exit `0` | PASS |
| `cargo test -p db-pro-core destructive_confirmation_hash_binds_exact_sql_target_version_and_input --offline --locked` | **1 passed / 0 failed / 580 filtered out** | PASS |
| `cargo test -p db-pro-runtime agent_orchestrator --offline --locked` | **20 passed / 0 failed / 25 filtered out** | PASS |
| `cargo test -p db-pro-runtime destructive_confirmation_exact_hash_reaches_sqlite_only_after_match --offline --locked` | **1 passed / 0 failed / 44 filtered out** | PASS real SQLite executor path |
| `cargo test -p db-pro-app confirmation --offline --locked` | **27 passed / 0 failed / 763 filtered out** | PASS |
| `cargo test -p db-pro-app destructive_ --offline --locked` | **17 passed / 0 failed / 773 filtered out** | PASS destructive/security/UI regression filter |
| `cargo test -p db-pro-ui agent_composer --offline --locked` | **6 passed / 0 failed / 807 filtered out** | PASS composer regression filter |
| `cargo test -p db-pro-native continue_agent_run_preserves_confirmation_request_hash --offline --locked` | **1 passed / 0 failed / 46 filtered out** trong binary unit suite; integration filter 0 test | PASS |
| `cargo test --workspace --offline --locked` | **2588 passed / 0 failed / 88 ignored** across 31 test-result suites; doc tests 0/0 | PASS |
| `cargo check --workspace --offline --locked` | exit `0` | PASS |
| `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` | exit `0` | PASS |
| `cargo build -p db-pro-native --features capture --offline --locked` | exit `0` | PASS |
| `cargo build --release --offline --locked -p db-pro-native` | exit `0` | PASS |
| `bash scripts/check-ui-architecture.sh` | `UI architecture boundary: PASS` | PASS |
| `python3 tools/cc-scan.py <28 changed/untracked rust files> --fail-on error` | exit `0`; score 94/100, `error=0`, `warning=6` | PASS với warning |
| destructive manifest validation | `manifest_ok artifacts=6 dimensions=exact candidate_sha=null` | PASS |
| `bash .skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` | 10 pass / 0 fail / 6 warning | PASS với ratchet warnings |
| `cargo +nightly fmt --all -- --check` | **FAILED — inherited/outside diff** | FAIL đã ghi nhận |

Sáu cc-scan warning là `LONG_FUNCTION` hiện có trong `app_lifecycle.rs`, nợ cũ trong `data_cleanup_capture.rs` và một `LINE_TOO_LONG` kế thừa trong `workspace_actions.rs` ngoài hai dòng reset fixture mới; file destructive confirmation mới đạt 100/100 không warning sau khi tách thành gather/body/target/overview/sql/footer helpers. Sáu clean-code warning là ratchet/heuristic nợ hiện có (`large_enum_variant` allow cũ, numeric casts trong painter component, function/file length và clone-count heuristics). Full workspace fmt fail với các file ngoài slice; scoped final check trên các file đã đổi PASS.

Regression bảo vệ các hành vi chính:

- hash đổi khi whitespace SQL, connection target, schema target hoặc document version đổi;
- wrong approval hash fail closed trước execution (`ConfirmationMismatch`, runner count vẫn 0), còn exact hash resume và execute đúng một lần;
- real SQLite runtime/executor path giữ nguyên bảng `agent_victim` sau wrong hash và chỉ drop bảng sau exact hash;
- event confirmation expose exact SQL/connection/schema/document version;
- app reducer và command continuation giữ nguyên hash và preview binding;
- native translation không drop hash ở UI→runtime boundary;
- acknowledgement reset cho từng confirmation mới;
- destructive Execute yêu cầu cả acknowledgement và active target;
- cross-tab modal hiển thị warning + `Open target query`;
- inline destructive thread không còn render Execute/Reject hoặc raw SQL như decision card;
- waiting state không còn dùng label `Thinking…`;
- deterministic capture fixture không dispatch provider/database operation.

Giới hạn SEC-02/UX: chưa có independent security review; chưa có candidate SHA; real database proof mới phủ SQLite destructive execution, chưa phủ PostgreSQL; worker vẫn fail closed bằng `AgentFailed` khi mismatch và orchestrator không được tiếp tục sau mismatch. Visual matrix phủ cả normal active-target và cross-tab state; screen-reader evidence phủ AccessKit semantic tree/headless audit nhưng chưa phải VoiceOver/Narrator interactive UAT. Slice này không đóng host-capability-broker hay các SEC rows khác.

## 9. Giới hạn đã biết

- Copy hiện materialize toàn bộ source/target result; conflict lookup là `SELECT COUNT(*)` parameterized cho từng source key (N+1); chưa có streaming/batch proof.
- UI yêu cầu người dùng nhập conflict key; chưa tự suy ra unique key từ introspection.
- PostgreSQL, SQLite, MySQL và SQL Server đều đã có live typed-copy/rollback evidence riêng; MySQL còn có metadata-lock proof.
- SEC-01/SEC-11 đã có independent ACCEPT WITH P2 cho strict parser/custom gate; wiring-order regression và real custom-archive round-trip PostgreSQL/`pg_restore` 17.12 đã PASS. Evidence vẫn là provisional dirty tree, chưa có candidate commit SHA và chưa có canonical final approval; chưa có runtime 18.7/19 hay exploit proof trên archive crafted.
- P2 kế thừa còn mở: crash-safe pgpass cleanup; crash-safe custom-spool cleanup; Windows runtime proof cho immediate plain-spool unlink; trusted executable/PATH resolution phải được xác nhận trong deployment policy. Plain/custom input có default 8 GiB và streaming enforcement; SQLite có metadata limit trước validation.
- Split review và Agent patch confirmation đã hoàn tất trong slice này. Các differentiator còn lại (GPU/vector text, Ghostty-VT, generative UI/diagram, Luau, WASM/gateway) chưa triển khai.
- Source review dùng lightweight Rust/JSON/YAML highlighters, không claim full language parser. Split viewer chưa có loading state vì dữ liệu là local/synchronous.

### 8.1 P2 accessibility/keyboard hardening final — commit `ca43eaa0`

P2 lớn đã được hoàn thiện trong implementation commit `ca43eaa0278ed3da28cddf0d5c5ab010f25d9c23`:

- typed confirmation theo rủi ro: `DROP` bắt buộc cho multi-statement destructive scripts, target non-Development, hoặc unknown environment; single-statement Development vẫn chỉ cần acknowledgement;
- exact SQL preview dùng SQL highlighter theo driver mà không thay đổi bytes;
- cross-tab confirmation có deterministic fixture và PNG matrix riêng;
- modal capture/restore focus id trước khi modal lấy focus; fallback vẫn là editor/composer khi không có focus trước đó;
- dialog backdrop có accessible label `Dismiss dialog`; destructive dialog, safe actions và typed input xuất hiện trong AccessKit tree;
- keyboard hint nằm trong footer nên không bị clip ở 1280×800.

| Gate cuối | Kết quả | Trạng thái |
|---|---|---|
| `cargo test --workspace --offline --locked` | **2594 passed / 0 failed / 88 ignored** across 31 suites | PASS |
| `cargo check --workspace --offline --locked` | exit `0` | PASS |
| `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` | exit `0` | PASS |
| `cargo build --release --offline --locked -p db-pro-native` | exit `0` | PASS |
| `cargo build -p db-pro-native --features capture --offline --locked` | exit `0` | PASS |
| destructive focused tests | **23 passed / 0 failed** trong filter `destructive_` trước refactor cuối; workspace pass sau refactor là gate đầy đủ | PASS |
| headless UI audit Light 1280×800 | **0 errors / 0 issues / 254 widgets**, 11 pass / 1 not_applicable | PASS |
| `bash scripts/check-ui-architecture.sh` | `UI architecture boundary: PASS` | PASS |
| scoped rustfmt + `git diff --check` | exit `0` | PASS |
| scoped `cc-scan` trên hai file được refactor cuối | score 100/100, error=0, warning=0 | PASS |
| clean-code ratchet | 10 pass / 0 fail / 6 inherited-heuristic warnings | PASS |
| manifest validation | **12 artifacts, dimensions exact, candidate_sha `ca43eaa0278ed3da28cddf0d5c5ab010f25d9c23`** | PASS |

Visual evidence hiện gồm 12 PNG exact-size: normal + cross-tab × Light/Dark × 1280×800/1440×900/1920×1080, cùng `audit-light-1280x800.json`. Manifest SHA-256 `24e984488f89ba592c94774e4723ab90bd0a6c0a5c97403e8fcf66c9f3406673`; capture binary SHA-256 `5c41f4c5ff86c5ecdbeb72e3faad790e61952dec17eeb63a61ccf6324716e817`.

Một failure infrastructure tunnel socket xuất hiện trong lần workspace-test đầu (`Connection reset by peer`) nhưng test đơn lẻ pass 1/1 và workspace rerun pass đầy đủ; không có evidence liên quan slice này.

## SEC-02 final security closure evidence — b0da879d

- Implementation commits: `e36957bf98f85921cf9fb89b112a07e1e15e52b3`, `ca43eaa0278ed3da28cddf0d5c5ab010f25d9c23`, `27222b502dbb6e7ccf77d8f6cef5d1b9626c80cb`, `b0da879d9543fdc1c28d93e43afe2505a0907220`.
- Independent external-agent security review of `e36957bf^..b0da879d`: **ACCEPT WITH P2**, P0=0 / P1=0 / P2=7. Reviewer confirmed all three original P1s and all three second-round P1s are closed in source for PostgreSQL and SQLite.
- Final gates at implementation HEAD: workspace test **2621 passed / 0 failed / 94 ignored** across 31 suites; `cargo check` and clippy workspace/all-targets exit 0; capture build exit 0.
- PostgreSQL 18.6 live proof passed for wrong/exact hash execution, lock-wait negative/positive controls, pool-wait DROP, transactional DROP, and DELETE RETURNING revocation (`postgres-live-proof.log`).
- Visual/accessibility evidence: 12 exact-size PNGs, AccessKit regression, headless audit 0 errors/0 issues/253 widgets. Manifest candidate `b0da879d9543fdc1c28d93e43afe2505a0907220`; manifest SHA-256 `6086d0e8efbf07210fb616175127591facc2cc1cec8e1f0e4fd0561ca4238d8d`; capture binary SHA-256 `6bba73f57218437dac747e50430aeb086d8be6c3af1935abed8a91bf95654970`.
- Remaining P2 disposition: documented residual limitations, not completion blockers — imprecise sticky mutation-outcome flag, inherited connection-wide PG cancel, MySQL/SQL Server revocation revalidation gaps outside PG/SQLite scope, thin release-mode/live-test automation, small SQLite interrupt window, and inherited UI feedback gaps. VoiceOver/Narrator interactive UAT remains unavailable due macOS SIP/TCC automation limits.


## SEC-02 post-review cancellation hardening — 9dd43b54

- Implementation commit: `9dd43b54bf0700648930ab391acf105dfe6f7398` on top of prior reviewed tip `45466a96`.
- Independent external-agent security review of exact range `45466a96..9dd43b54`: **ACCEPT WITH P2**, introduced P0=0/P1=0/P2=2; inherited-open P0=0/P1=0/P2=4. No confirmation bypass or destructive fail-open regression was demonstrated.
- Fixed in this round: SQL Server SHOWPLAN restore is attempted after planning errors and failed restore attempts session replacement; PostgreSQL cancellation revalidates exact backend-operation identity after control-connect; SQLite caller-open queued transactions report `LeftOpen` and deterministic in-statement interruption tests replace the transaction timing thread; mutation outcome has an explicit `TRANSACTION_FINAL_OUTCOME_UNKNOWN` contract; pre-first-event Stop now dispatches request-scoped cancellation with immediate pending feedback and lost-reply timeout.
- Final gates: workspace test **2636 passed / 0 failed / 101 ignored** across 31 suites; `cargo check` and clippy workspace/all-targets exit 0; release native build exit 0; UI architecture scan PASS; scoped rustfmt and `git diff --check` PASS; scoped cc-scan error=0.
- Live disposable-fixture proofs passed: PostgreSQL pool-wait DROP/transactional DROP/DELETE RETURNING/EXPLAIN revocation (4), lock-wait negative/positive cancellation controls, MySQL pool-wait revocation, SQL Server session-wait revocation and SHOWPLAN restoration probe.
- Residual reviewer P2s are documented rather than hidden: embedded single-statement transport errors can still be conservative/imprecise, a narrow parked-before-first-event Stop mapping race remains, caller-controlled SQLite transaction-control edge cases require care, one legacy SQLite timing test remains, PostgreSQL pid ownership is not atomic through the signal itself, SQL Server failed session replacement is not fully quarantined, and ignored live tests still depend on fixtures.

### Tổng kết bằng tiếng Việt
SEC-02 đã có independent review **ACCEPT WITH P2** trên exact range tới `b0da879d`; không còn P0/P1. PostgreSQL/SQLite cancellation ordering, DELETE RETURNING revocation, SQLite between-statement/pre-commit checks và truthful cancellation đã được đóng. Còn lại là các giới hạn P2 đã ghi nhận, không phải blocker.

## W2-14 Oracle initial adapter slice — provisional dirty-tree evidence

Ngày kiểm tra: 2026-12-02. Baseline HEAD: `ed5ba1f17b262b69ad237af9bd815f7f457edcc3`; source changes are uncommitted, so this is provisional evidence, not an exact candidate-commit approval. Provider driver: `oracle-rs` 0.1.7. Fixture: Oracle Free 23 slim container `dbpro-oracle-check`, service `FREEPDB1`, loopback port `15219`.

| Lệnh | Kết quả | Trạng thái |
|---|---|---|
| `cargo check --workspace --message-format short` | exit `0` | PASS |
| `cargo build --release --locked -p db-pro-native` | exit `0` | PASS |
| `cargo build --release --locked -p db-pro-native --features capture` | exit `0` | PASS |
| `DB_PRO_ORACLE_HOST=127.0.0.1 DB_PRO_ORACLE_PORT=15219 DB_PRO_ORACLE_SERVICE=FREEPDB1 DB_PRO_ORACLE_USER=system DB_PRO_ORACLE_PASSWORD=… cargo test -p db-pro-infrastructure --test oracle_live -- --ignored --nocapture` | **1 passed / 0 failed / 0 ignored**, exit `0` | PASS |
| `rustfmt --edition 2021 --config skip_children=true crates/infrastructure/src/oracle/connector.rs crates/infrastructure/tests/oracle_live.rs` | exit `0` | PASS |
| `git diff --check` | exit `0` | PASS |

Live proof covers test/connect/disconnect, bound `SELECT :1 AS VALUE FROM DUAL`, `NUMBER`/`VARCHAR2` result mapping, CREATE/INSERT/SELECT/DROP, and table/column/primary-key introspection in the current schema. Oracle identifiers normalize to uppercase. The adapter does not claim broad schema support: cross-schema discovery, views, indexes, foreign keys, LOB/unmapped value types, transactions, structured mutation, cancellation, backup, and server-enforced read-only sessions remain unsupported or unverified and are capability-gated. DDL issued through the SQL editor is not advertised as atomic.

Native form evidence was captured and visually inspected in Light/Dark at 1280×800, 1440×900 and 1920×1080, plus pending-test and validation-error states at 1280×800. Files are in `/home/vietis/.agents/outputs/db-pro/artifacts/oracle-ui/`. This verifies selection and rendering of the Oracle connection form; it is not a full UI-to-Oracle query workflow test.

Oracle W2-14 remains open: DATE/TIMESTAMP/LOB coverage, timeout/error/cancel contract tests, remaining introspection surfaces, transaction semantics, and server-version manifest are not complete. No completion claim is made for the overall Oracle provider slice.

### Tổng kết bằng tiếng Việt
Đã thêm Oracle `oracle-rs` adapter slice, bật form Oracle và kiểm chứng connect/query/binds/introspection/DDL trên Oracle thật; `cargo check`, capture build và 1 live test đều đạt. W2-14 vẫn đang mở vì DATE/TIMESTAMP/LOB, timeout/error/cancel matrix và nhiều bề mặt schema chưa được chứng minh.
