# Findings — DBX parity và sáu differentiator

Ngày cập nhật: 2026-12-01
Baseline DB Pro: `fcc8f3605e4d0cf173d660bc79707ef683fae0ca`  
DBX audit: `2ee4168b4f1928f3e9db34a3c524d1a6d4ed41e8`  
Phạm vi: source/capability audit, P1 table-copy/provider correctness và threat-model shared gates. Chưa phải independent approval.

## 1. Provider/data findings tại baseline SHA

| ID | Severity | Bằng chứng tại `fcc8f3605e4d0cf173d660bc79707ef683fae0ca` | Failure scenario | Trạng thái |
|---|---|---|---|---|
| COPY-01 | P1 | `crates/core/src/application/table_copy.rs:173,181-185,204-250,304-322` dùng `string_rows`/`cell_text`; cột đầu tiên là key và target key so sánh bằng `String` | Binary `0xff` thành UTF-8 lossy; NULL/boolean/decimal/temporal đổi kiểu; collision collation/case gây Skip/Delete sai row | Candidate tree dùng typed `CellValue` → `QueryParam`, explicit composite key và parameterized DB count; core/app tests PASS; live copy/rollback PASS trên cả bốn provider |
| COPY-02 | P1 | `crates/core/src/application/table_copy.rs:249-268` Replace delete không có `max_affected_rows` | Key không unique hoặc race xóa nhiều row dù conflict policy yêu cầu tối đa một | Candidate tree guard `Some(1)`; core tests PASS |
| COPY-03 | P1 | `crates/core/src/application/table_copy.rs:49-62,83-121` transaction không nhận target table names | MySQL target có thể đổi storage engine sau preflight và trở thành nontransactional trước khi write | Candidate tree truyền mọi target vào transaction; MySQL validate engine trên cùng connection sau `BEGIN`/`SAVEPOINT`; runtime metadata-lock proof PASS |
| COPY-04 | P1 | `crates/infrastructure/src/mysql/query_mapper.rs:34-40` bind `TIME` qua `chrono::NaiveTime` | MySQL `TIME` hợp lệ ngoài 24h hoặc âm bị từ chối/sai giá trị | Candidate tree bind `sqlx::mysql::types::MySqlTime`; mapper test PASS; live typed copy PASS |
| COPY-05 | P1 | `crates/infrastructure/src/sqlserver/query_mapper.rs:101-105` format `DATETIME2` với `%.6f` | Mất chữ số thứ bảy (100 ns) khi đọc rồi copy | Candidate tree giữ 7–9 chữ số theo precision; mapper test PASS; live typed copy PASS |

Giới hạn còn lại của copy: conflict lookup hiện là `SELECT COUNT(*)` parameterized cho mỗi source key (N+1), toàn bộ result được materialize; chưa có streaming/batch proof. Không được claim hiệu năng cải thiện.

## 2. Threat-model findings tại baseline SHA

| ID | Severity | Bằng chứng tại `fcc8f3605e4d0cf173d660bc79707ef683fae0ca` | Failure scenario / yêu cầu |
|---|---|---|---|
| SEC-01 | **P0** | `crates/infrastructure/src/backup/pg_dump.rs:133-155,316-327` đưa plain dump trực tiếp vào `psql -f` | Dump không tin cậy chứa `\! command` hoặc `\copy ... PROGRAM 'command'` thực thi lệnh local. Phải reject meta-command trước khi invoke, ưu tiên custom archive, và có regression/security review trước khi gọi là an toàn |
| SEC-02 | P1 | `crates/core/src/domain/agent_workflow.rs:89-96,367-382`; `crates/runtime/src/agent/orchestrator.rs:309-314,381-383,556-573`; `crates/app/src/agent/agent_workflow_reducer.rs:20-30,67-83` | Destructive SQL có trong `ToolRequested` nhưng confirmation chỉ giữ kind/preview `None`; approval không gắn exact SQL/target/params. Cần immutable request hash và preview đầy đủ |
| SEC-03 | P1 | `crates/core/src/domain/audit.rs:143-171` baseline chỉ thay occurrence đầu cho mỗi marker | Nhiều password/bearer/URI trong một log làm occurrence sau rò rỉ. Pre-existing working-tree patch có vẻ lặp lại redaction, nhưng chưa có committed SHA/runtime evidence nên chưa đóng |
| SEC-04 | P1 | `crates/app/src/agent/agent_workflow_reducer.rs:43-52`; `crates/app/src/agent/agent_workflow_state.rs:69`; `crates/core/src/domain/audit.rs:129-137,385-391,502-508` | Agent audit chỉ memory, evict sau 30, `confirmed:false`; `audit:csvlog=` cho phép path đọc bất kỳ file CSV-shaped. Cần durable redacted audit và path allowlist/selection tường minh |
| SEC-05 | P1 | `crates/runtime/src/worker.rs:1337-1369`; `crates/app/src/agent/agent_actions.rs:364-366` | Cancel abort/fire-and-forget rồi publish `Cancelled` khi provider chưa acknowledge; mutation/request có thể tiếp tục. Cần awaited provider acknowledgement và terminal state trung thực |
| SEC-06 | P1 | `crates/app/src/files/ide_workspace_scan.rs:320-323,332-350,361-375,403-416` | Shell chỉ kill parent, không deadline, `BufRead::lines` + channel không giới hạn; child sống tiếp hoặc OOM. Cần process group/job object, deadline và byte/line/queue bound |
| SEC-07 | P1 | `crates/app/src/files/ide_workspace.rs:201-205,677-690,917-936`; `crates/app/src/files/ide_workspace_scan.rs:583-612` | Canonical check rồi write tách thời gian; local process thay symlink làm ghi ngoài workspace. Cần no-follow dirfd/openat-style race-safe write + atomic replace |
| SEC-08 | P2 | `crates/runtime/src/agent/mod.rs:176-179,240-262` | Timeout 60s không giới hạn response buffer; endpoint độc hại OOM trong deadline. Cần Content-Length và streamed byte cap |
| SEC-09 | P1 | `crates/infrastructure/src/secret/keyring_vault.rs:110-120`; `crates/runtime/src/lib.rs:75,146-180` | Debug/explicit fallback derive key/salt từ service name công khai; người có `secrets.json` suy ra key. Release mặc định không bật, nhưng opt-in/debug vẫn rủi ro. Cần fail-closed hoặc random key protected by platform store + migration |
| SEC-10 | P1 (exploit chưa runtime-proven) | `crates/core/src/domain/safety.rs:53-54,254-255`; callers `crates/core/src/domain/agent.rs:381-382`, `crates/runtime/src/agent/executor.rs:454-475`, `crates/app/src/query_workbench/query_execution_actions.rs:68`; execution `crates/core/src/application/query_service.rs:221-223` | Classifier mặc định PostgreSQL trong khi driver thật khác; classification divergence đã xác nhận, chưa chứng minh destructive cross-provider exploit. Cần thread dialect/session mode và fail-closed construct |
| SEC-11 | **P0** | `crates/infrastructure/src/backup/pg_dump.rs` baseline custom-restore path invoke `pg_restore` không version gate | Crafted non-plain archive có thể thực thi code trong OS process `pg_restore` (CVE-2026-116314). Candidate tree yêu cầu cùng resolved executable vượt 17.12/18.7/19+ gate trước SSH/pgpass/restore; strict parser và subprocess ordering regression PASS |

Không có finding nào ở bảng SEC-02…SEC-10 được coi là resolved chỉ vì đã nhận diện. P0/P1 phải resolve, reject có bằng chứng, hoặc downgrade có trước khi plan có thể vào REVIEW/COMPLETED.

## 3. Shared mitigation contract

Mọi CLI, MCP, browser gateway, agent tool, JDBC, Luau, terminal và generative UI phải dùng chung:

```text
authorize(principal, capability, resource, request_hash) → Lease | Confirmation | Deny
```

Yêu cầu bắt buộc:

- deny-by-default; lease gắn caller, hết hạn, single-use;
- bind exact resource/SQL hash/document version và connection target;
- opaque credential handle; không đưa raw native secret/keyring/PTY sang browser/plugin;
- filesystem dùng dirfd/no-follow; argv allowlist; environment/cwd/process tree được cô lập;
- destination allowlist; CPU/memory/row/byte/time limits;
- cancellation phải được provider/process acknowledge trước terminal success;
- durable, bounded, redacted audit; retention là chính sách tường minh, không phải evict ngầm 30.

## 4. SEC-01 working-tree checkpoint — 2026-11-30

Independent review đầu trả **BLOCK / P0**: version gate major-only còn chấp nhận `psql` 17.0–17.10 và 18.0–18.5, tức các bản còn dính CVE-2026-6464 (inline COPY data bị coi là lệnh khi COPY fail) và CVE-2026-18408 (backquote expansion trước khi so khóa `\unrestrict`). Advisory chính thức xác nhận bản sửa là PostgreSQL 17.11 và 18.6; DB Pro cũng yêu cầu restricted mode nên chỉ nhận 17 minor ≥11, 18 minor ≥6, hoặc 19+, và reject version thiếu minor.

Một P0 kế thừa khác (SEC-11) nằm ở custom restore: non-plain archive được đưa thẳng vào `pg_restore` chưa patch. Advisory CVE-2026-116314 xác nhận crafted archive có thể thực thi code trong OS process; bản sửa yêu cầu 17 minor ≥12, 18 minor ≥7 hoặc 19+. Version output phải đúng `tool (PostgreSQL) major.minor`; development/prerelease/garbage suffix, thiếu minor và output thừa đều fail closed. Resolved executable được check rồi invoke lại, không resolve lần hai.

Reviewer độc lập thứ hai trả **BLOCK / P0** vì parser shared còn nhận suffix và multiline output. Ba failing tests đã chứng minh parser permissive; parser strict mới đạt **13 passed / 0 failed**. Fresh independent re-review trên strict parser/custom gate trả **ACCEPT WITH P2**, P0=0/P1=0/P2=1. P2 duy nhất là thiếu regression đi qua `restore()` để chứng minh rejection xảy ra trước SSH/pgpass/restore; `custom_restore_preflight_rejects_old_tool_before_connection_side_effects` hiện PASS và chứng minh chỉ có `pg_restore --version`, không có SSH hay pgpass. Toàn bộ backup module: **39 passed / 0 failed**; infrastructure suite: **297 passed / 0 failed / 86 ignored** theo điều kiện fixture.

Plain restore dùng lexical validation như early screen, copy nguyên byte sang private spool, thêm `\restrict <random key>` + `SET standard_conforming_strings = on`, chạy executable đã resolve bằng `-X`, và chỉ chạy sau version preflight thành công. Runtime thật `PgDumpEngine → psql 17.12 → PostgreSQL 17.12` PASS cho normal COPY, chặn `\copy ... PROGRAM`, failed COPY + backquoted `\unrestrict`, dynamic session-setting change và `set_config`; mọi canary đều không xuất hiện. Xem `VERIFICATION.md` §7.

**Chưa đóng SEC-01.** Đây là provisional dirty-tree evidence, chưa có candidate commit SHA theo hợp đồng; verdict ACCEPT WITH P2 chưa phải canonical approval. Còn thiếu real custom-archive runtime, runtime exploit reproduction trên vulnerable 17.10, real 18.6 và Windows proof. P2 kế thừa vẫn phải xử lý hoặc track rõ: crash-safe spool cleanup, crash-safe pgpass cleanup và unbounded plain-input spooling. Lexer không phải SQL parser và restricted mode không sandbox arbitrary SQL; SQL `COPY ... TO PROGRAM` vẫn là hành vi server-side bên ngoài phạm vi SEC-01. Trusted executable/PATH resolution là một giả định vận hành phải được ghi nhận.

## 5. SEC-02 working-tree checkpoint — 2026-12-01

Candidate tree đã thêm immutable SHA-256 request hash cho agent confirmation. Payload hash gồm protocol version, session/run/document identity, connection/schema target, document version, tool và toàn bộ serialized tool input; SQL được giữ nguyên byte/whitespace thay vì dùng fingerprint đã trim. `ConfirmationRequired` mang hash, input fingerprint, SQL, document version, connection/schema; UI hiển thị target query, target database/schema/version và exact SQL trước khi Execute/Reject. `ContinueAgentRun` phải trả đúng hash đang pending; runtime đồng thời recompute hash từ immutable pending request và fail closed bằng `ConfirmationMismatch` trước khi execute.

Regression hiện có ở core (hash đổi khi whitespace SQL, connection, schema hoặc document version đổi), runtime orchestrator (wrong hash không execute; exact hash execute đúng một lần), real SQLite executor path (wrong hash giữ nguyên bảng, exact hash mới `DROP TABLE`), app reducer/action (hash và preview đi vào `ContinueAgentRun`), native translation (hash không bị drop ở UI→runtime boundary) và deterministic native visual fixture Light/Dark × 3 viewport. Không có separate parameter channel trong `AgentToolInput::Query` hiện tại; toàn bộ executable input được serialize vào hash.

Sau layout/UX audit, destructive decision surface đã được nâng từ inline sidebar card thành centered modal 680px. Modal hiển thị friendly query/connection/environment/schema/version target, destructive-operation overview, exact SQL với Copy SQL, irreversible warning và acknowledgement checkbox; Execute chỉ enabled sau acknowledgement và khi target query đang active. Cross-tab confirmation có warning + `Open target query`; composer input/Enter submit bị chặn trong lúc run/approval active; trạng thái chờ là `Waiting for your approval…` thay vì `Thinking…`. Inline thread chỉ còn compact waiting marker, không còn Execute/Reject trong sidebar. Capture fixture cũng reset query session đã restore trước khi seed, nên deterministic visual evidence không bị workspace local/cap 50 tab làm nhiễu. P2 accessibility pass bổ sung keyboard hint, labeled dialog anchor/backdrop cho assistive technology, pre-modal focus restore, typed DROP risk gate và syntax-highlighted exact SQL. Đây là UX hardening cho cùng provisional SEC-02 tree, không phải canonical closure.

**Chưa đóng SEC-02 canonical.** Implementation đã có commit `e36957bf98f85921cf9fb89b112a07e1e15e52b3` và P2 hardening commit `ca43eaa0278ed3da28cddf0d5c5ab010f25d9c23`; canonical closure vẫn cần independent security review. P2 lớn đã phủ typed confirmation, syntax-highlighted SQL, cross-tab PNG matrix, pre-modal focus restore và AccessKit/headless-audit evidence. Slice này có real SQLite executor evidence nhưng chưa có PostgreSQL destructive execution proof, chưa có VoiceOver/Narrator interactive UAT và không thay thế host-capability-broker ở SEC/W1-13.

## 6. Review verdict

**BLOCK** cho completion/merge readiness: SEC-02 đã có provisional mitigation nhưng chưa canonical close; SEC-03…SEC-07 và SEC-09…SEC-10 là P1 chưa đóng. SEC-01/SEC-11 đã mitigate P0 trong working tree và có independent ACCEPT WITH P2, nhưng chưa được đóng canonical vì thiếu candidate SHA và một số runtime/cleanup gate. Self-review này không thay thế independent approval. Slice table-copy/source-review được phép tiếp tục verification nhưng không được dùng để che hay rải rác các finding bảo mật này.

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
