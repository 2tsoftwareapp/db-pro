# Verification — DBX parity và sáu differentiator

Ngày cập nhật: 2026-11-30  
Baseline DB Pro: `fcc8f3605e4d0cf173d660bc79707ef683fae0ca`  
Phạm vi hiện tại: các slice `table-copy-integrity`, `source-review` diff/syntax/unified/split viewer + Agent patch confirmation và `plain/custom-restore` security; toàn bộ Wave 0–3 vẫn đang mở.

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

### 4.3 Native transfer form — PENDING

Chưa có capture Light/Dark ở 1280×800, 1440×900, 1920×1080 cho normal/error/success state. App unit tests không thay thế runtime visual evidence.

## 5. Static / workspace gates

| Gate | Trạng thái | Ghi chú |
|---|---|---|
| `rustfmt +nightly` trên các file Rust thuộc slice | PASS | Full fmt check không báo diff trong bất kỳ file Rust nào của slice |
| `git diff --check` | PASS | Không có whitespace error |
| `cargo +nightly fmt --all -- --check` | **FAILED — inherited** | 76 diff ở file ngoài slice; không có diff trong file Rust của slice |
| `cargo check --workspace --locked` | PASS tại tree hiện tại | Exit `0` sau refactor target-aware và fixture |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS tại tree hiện tại | Exit `0` sau refactor target-aware và fixture |
| `cargo test --workspace --locked` | PASS tại tree hiện tại | **2568 passed / 0 failed / 87 ignored** across test binaries; doc tests 0/0 |
| `cargo build --release --locked -p db-pro-native` | PASS tại tree hiện tại | Exit `0` |
| `bash scripts/check-ui-architecture.sh` | PASS | `UI architecture boundary: PASS` |
| `bash .skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` | PASS | 11 pass / 0 fail / 5 warning; warning là nợ kích thước/cast/parameter-count trong ratchet |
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

## 8. Giới hạn đã biết

- Copy hiện materialize toàn bộ source/target result; conflict lookup là `SELECT COUNT(*)` parameterized cho từng source key (N+1); chưa có streaming/batch proof.
- UI yêu cầu người dùng nhập conflict key; chưa tự suy ra unique key từ introspection.
- PostgreSQL, SQLite, MySQL và SQL Server đều đã có live typed-copy/rollback evidence riêng; MySQL còn có metadata-lock proof.
- SEC-01/SEC-11 đã có independent ACCEPT WITH P2 cho strict parser/custom gate; wiring-order regression và real custom-archive round-trip PostgreSQL/`pg_restore` 17.12 đã PASS. Evidence vẫn là provisional dirty tree, chưa có candidate commit SHA và chưa có canonical final approval; chưa có runtime 18.7/19 hay exploit proof trên archive crafted.
- P2 kế thừa còn mở: crash-safe pgpass cleanup; crash-safe custom-spool cleanup; Windows runtime proof cho immediate plain-spool unlink; trusted executable/PATH resolution phải được xác nhận trong deployment policy. Plain/custom input có default 8 GiB và streaming enforcement; SQLite có metadata limit trước validation.
- Split review và Agent patch confirmation đã hoàn tất trong slice này. Các differentiator còn lại (GPU/vector text, Ghostty-VT, generative UI/diagram, Luau, WASM/gateway) chưa triển khai.
- Source review dùng lightweight Rust/JSON/YAML highlighters, không claim full language parser. Split viewer chưa có loading state vì dữ liệu là local/synchronous.
