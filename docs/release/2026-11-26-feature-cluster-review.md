# Review theo cụm tính năng — 2026-11-26

## 1. Claim

| Trường | Giá trị |
|---|---|
| Agent identity | Codex — review theo luồng tính năng |
| Task state | Done |
| Reviewed SHA | `fcc8f3605e4d0cf173d660bc79707ef683fae0ca` |
| Baseline SHA để phân biệt regression | `42d1c82f7d3af5c23a552becd6d5b6446ce2e11d` |
| Branch / PR | `main`; các thay đổi đã Merged; không tạo PR trong lượt review |
| Phạm vi | Đợt thay đổi mới nhất sau #566, gồm backlog #567–#612, export #615–#624 và release closeout. Review caller/callee, contract và test theo cụm bên dưới. |
| Ngoài phạm vi | Sửa sản phẩm, commit/push, mở issue, chứng nhận phát hành, kiểm tra từng dòng toàn bộ repository, GUI UAT đầy đủ. |

Đã chạy `git fetch --prune origin`: local/remote không lệch commit (`0 0`), working tree ban đầu sạch. Không có commit mới để fast-forward. Mọi nhận định source trong báo cáo và các file evidence đều gắn với **Reviewed SHA** ở trên; line number dưới đây là tại SHA đó. Diff có 279 file, +10.943/−1.716 dòng; đây là review theo các luồng rủi ro, không phải tuyên bố đã đọc từng dòng của cả 279 file.

Bắt đầu bằng skill `code-review`, đối chiếu hướng dẫn `code-review-and-quality` và `clean-code`, workflow `.agents/`, architecture và provider contract. Đã tìm memory với `review mutation query connection`, `export`, `mutation`; không có entry liên quan trực tiếp được dùng làm bằng chứng hành vi. Không ghi/cập nhật memory.

## 2. Progress checkpoint

- [x] Fetch remote, xác nhận trạng thái local và chốt SHA.
- [x] Tách các cụm tính năng, đọc diff cùng boundary và test liên quan.
- [x] Chạy workspace test, Clippy, formatter và UI architecture gate.
- [x] Tái hiện trên SQLite memory và PostgreSQL 18.6 tạm, không dùng database của người dùng.
- [x] Lưu finding có vị trí, điều kiện, tác động, hướng sửa và giới hạn bằng chứng.
- Remaining acceptance rows: n/a cho lượt review; sửa lỗi là công việc tiếp theo.
- Dependency/blocker changes: không có blocker ngăn hoàn thành review.

| Cụm | Phạm vi đã đối chiếu tại Reviewed SHA | Kết quả |
|---|---|---|
| Kết nối và safety | Draft/config mapping, trạng thái Test/Save và session, SQLite open mode, PostgreSQL readonly, safety policy | R5 — P1 còn tồn tại; SQLite có open flags độc lập, không suy ra từ PostgreSQL |
| SQL editor và thực thi | CTE/result routing, Run-all, formatter, analysis cache, execution caller; đọc thay đổi buffer/IME/focus | R1, R2 — hai P1 regression |
| Provider và kiểu dữ liệu | PostgreSQL binary array/JSON/numeric, typed params, decoder contract | R3, R4 — hai P1 regression |
| Table/grid/mutation/schema | Typed PK/insert qua bridge, ChangeSet identity, Rc result ownership, failure banner, SQLite stored DDL/generated columns, MySQL joined mutation savepoint | Chưa xác nhận thêm finding trong các đường đã đọc; MySQL/SQL Server live chưa chạy |
| Export/clipboard | CSV raw/safe, null mode, BOM, default path, atomic file write và caller Copy CSV | R7 — P2 regression |
| History và i18n/presentation | History save/failure/migration v3–v4, credential redaction, các thay đổi label/optional-value formatting | R6 — P1 còn tồn tại; không chứng nhận đầy đủ mọi locale |
| Workspace và release | Background task/search/replace ownership, window sizing/persistence, macOS quit, CI trigger, release evidence | Chưa xác nhận thêm finding; không có GUI quit/cancel evidence hoặc cross-platform release run |

## 3. Implementation handoff / review request

n/a — không sửa source sản phẩm, không tạo regression test trong test suite và không commit/push. Chỉ thêm báo cáo và evidence của review trên `main`.

- Commit list của phạm vi: [commits.txt](evidence/readiness-2026-11-26-feature-cluster-review/commits.txt).
- File inventory của diff: [changed-files.tsv](evidence/readiness-2026-11-26-feature-cluster-review/changed-files.tsv). Đây là inventory, không phải nhãn “mọi dòng đã review”.
- Migrations/config implications của lượt review: không có. Migration history v3/v4 thuộc source được review.
- PR overlap: `gh pr list --state open --limit 50 --json number,title,headRefName` trả `[]` tại thời điểm kiểm tra; [snapshot](evidence/readiness-2026-11-26-feature-cluster-review/open-prs.json).
- Evidence runner, fixture và cách chạy lại: [README](evidence/readiness-2026-11-26-feature-cluster-review/README.md).

## 4. Review outcome

| Trường | Kết quả |
|---|---|
| Reviewed SHA | `fcc8f3605e4d0cf173d660bc79707ef683fae0ca` |
| Verdict | **BLOCK** — chưa đủ điều kiện chấp nhận/phát hành phạm vi đã review |
| Regression trong khoảng baseline → reviewed | P0=0, **P1=4**, **P2=1** |
| Lỗ hổng đã có trước baseline, còn tồn tại | P0=0, **P1=2**, P2=0 |
| Tổng finding hành vi | **P0=0, P1=6, P2=1** |
| CI disposition | Không trigger CI; chỉ chạy gate local bên dưới. Snapshot PR mở rỗng. |
| Next tasks unblocked | Sửa R1–R6 trước khi chấp nhận; sửa R7 độc lập. Chưa tạo issue hay PR mới. |

“Regression” ở đây so với baseline được chọn, không có nghĩa commit merge cuối cùng tự nó thêm toàn bộ lỗi. Review không thay đổi source nên không tạo regression mới trong lượt này. Các gate tại baseline chưa được chạy lại; không suy diễn kết quả gate baseline từ kết quả HEAD.

### R1 — [P1] Run-all phân loại sai SQL viết thường

**Vị trí:** `crates/core/src/domain/safety.rs:73–80`; caller `crates/core/src/application/query_service/query_classification.rs:11–16,34–38`. Regression thuộc đợt #589 (`67c8b593`).

`effective_statement_keyword` trả nguyên case của verb, trong khi classifier so với `SELECT`, `VALUES`, `PRAGMA`, `INSERT`… viết hoa. `select 1; select 2` được route qua `execute`, thay vì `query`. Tái hiện thực qua `QueryService.execute_multi`:

- SQLite memory: script viết hoa trả hai `ResultSet`; script viết thường lỗi `Execute returned results - did you mean to call query?` ở câu đầu.
- PostgreSQL 18.6: script viết thường báo không có lỗi nhưng trả `[Command, Command]` với hai tập row rỗng; bản viết hoa trả đúng 1 và 2.
- CTE viết thường cũng thất bại trên SQLite.

**Hướng sửa:** chuẩn hóa verb ở helper hoặc so khớp không phân biệt hoa/thường, gồm cả verb sau WITH và mutation RETURNING. Thêm test case lower/mixed case qua service cho từng provider.

**Evidence:** [SQLite/provider log](evidence/readiness-2026-11-26-feature-cluster-review/provider_repro.log), [PG service log](evidence/readiness-2026-11-26-feature-cluster-review/service_repro.log). Test classifier hiện tại chỉ kiểm tra các verb viết hoa nên không bắt lỗi này.

### R2 — [P1] Format toàn bộ buffer giữ analysis cũ, Run có thể lấy sai câu

**Vị trí:** `crates/app/src/query_workbench/query_helpers.rs:275–279`. Consumer: `crates/ui/src/query/query_document.rs`, `resolve_executable_sql`. Regression thuộc #605 (`541ba57e`).

Nhánh tìm được token sau format thay buffer rồi `return true` trước `doc.reanalyze(...)` và cập nhật search; nhánh fallback phía dưới có các bước đó. `QueryDocument.resolve_executable_sql` tiếp tục dùng text/range trong `analysis` cũ. Luồng render chỉ reanalyze khi có `response.changed` từ thao tác editor; thay buffer bằng formatter không tự tạo thao tác này.

Tái hiện bằng helper source được trích nguyên tại Reviewed SHA và `QueryDocument` thật:

```sql
select 1                                                  from users; select 2 from orders;
```

Đặt caret tại `orders`, format toàn bộ. Buffer mới là `SELECT 1
FROM users;
SELECT 2
FROM orders;`, caret=35 nhưng `buffer.version=1`, `analysis.version=0`. Resolver trả câu **`select 1 ... from users;`**. Sau khi reanalyze, resolver mới trả đúng câu thứ hai. Với script DML, cùng sai lệch có thể chọn nhầm mutation.

**Hướng sửa:** gom phần hoàn tất sau thay buffer để mọi nhánh cùng refresh analysis/search. Test phải assert SQL mà resolver sẽ gửi sau format nhiều câu, không chỉ assert text/caret.

**Evidence:** [editor_stale_repro.log](evidence/readiness-2026-11-26-feature-cluster-review/editor_stale_repro.log). Đây là automated evidence ở model/helper thật; chưa đi qua native GUI để bấm Run.

### R3 — [P1] Bộ giải mã mảng PostgreSQL bỏ qua kiểu nhị phân của phần tử

**Vị trí:** `crates/infrastructure/src/postgres/query_mapper.rs:607–628,632–649`. Regression thuộc #591 (`67c8b593`).

Header có element OID nhưng code bỏ qua; mọi element được `String::from_utf8`. Binary INT4 không phải chuỗi số. Mảng rỗng có ndim=0 lại bị tính là một phần tử; mảng nhiều chiều bị flatten dù shape là dữ liệu của cell.

Tái hiện qua `PostgresConnector.query` trên PostgreSQL 18.6:

| SQL | Kết quả tại Reviewed SHA |
|---|---|
| `SELECT ARRAY[1,2]` | Text chứa NUL/control bytes, không phải `{1,2}` |
| `SELECT ARRAY[-1]` | Toàn query lỗi `invalid PostgreSQL INT4[] array binary value` |
| `SELECT ARRAY[]::text[]` | Toàn query lỗi tương tự cho TEXT[] |
| `SELECT ARRAY[['a','b'],['c','d']]` | Thành `{a,b,c,d}`, mất số chiều |

**Hướng sửa:** decode theo element OID và giữ shape/lower bounds; nếu chưa hỗ trợ class thì giữ byte-exact read-only fallback theo provider value contract. Bao phủ empty/int/negative/multidimensional bằng payload thật hoặc live provider; test hiện tại gọi ví dụ “int array” nhưng thực tế tự xây OID=25 và element ASCII `"1"`, `"2"`.

**Evidence:** [provider_repro.log](evidence/readiness-2026-11-26-feature-cluster-review/provider_repro.log). SQLite không có binary-array path này: n/a.

### R4 — [P1] JSON parameter khai báo JSONB nhưng gửi payload TEXT

**Vị trí:** `crates/infrastructure/src/postgres/query_mapper.rs:103–114`, đặc biệt 108–110. Regression thuộc #592 (`67c8b593`).

`args.add(text)` mã hóa kiểu `&str`, nhưng vector đưa vào `prepare_with` bị gán `JSONB`. PostgreSQL nhận argument ở binary format JSONB nên chờ version byte `1`; byte đầu `{` là 123. Với `QueryParam::Json({"key":1})`, cả `SELECT $1::jsonb` và `SELECT $1::json` đều lỗi **`unsupported jsonb version number 123`**.

**Hướng sửa:** đồng bộ wire encoder với type OID; dùng JSON/JSONB encoder có version byte, hoặc khai báo parameter TEXT rồi cast có chủ đích tại SQL. Nếu cần giữ số/ký tự nguyên gốc, thiết kế raw JSON text type ở boundary thay vì gán metadata JSONB cho bytes TEXT.

**Evidence:** [json_history_repro.log](evidence/readiness-2026-11-26-feature-cluster-review/json_history_repro.log). Test mới hiện chỉ assert danh sách type có tên JSONB, không gửi parameter lên server. SQLite: n/a cho wire protocol này.

### R5 — [P1, inherited] PostgreSQL read-only vẫn có thể bị tắt bằng SELECT

**Vị trí:** `crates/infrastructure/src/postgres/connection_string.rs:38–45`; safety policy vẫn chấp nhận `SELECT set_config(...)`. Đây là lỗ hổng đã có trước baseline; #588 thêm một lớp bảo vệ nhưng chưa đóng được nó.

`default_transaction_read_only=on` là default có thể đổi của session, không phải ràng buộc bất biến. Với user database vốn có quyền ghi, `SELECT set_config('default_transaction_read_only','off',false)` được policy read-only chấp nhận. Khi pooled connection được dùng lại, `SELECT review_writer_b()` có INSERT bên trong chạy thành công; count tăng từ 0 lên 1. Comment nói default không thể bị tắt là không đúng với ca này.

**Hướng sửa:** thiết lập read-only transaction cho từng lease/query ở boundary thực thi, kiểm soát thay đổi mode và thêm test bypass qua SELECT; quyền role phía DB vẫn phải phù hợp cho những side effect nằm ngoài semantics read-only transaction. Không coi session default là chứng nhận đầy đủ của policy.

**Evidence:** [provider_repro_b.log](evidence/readiness-2026-11-26-feature-cluster-review/provider_repro_b.log): initial writer bị từ chối, `current_setting` sau set_config là `off`, writer sau đó trả 1 và count=1. Có nhường runtime 100 ms giữa các query để pool hoàn tất release/reuse. PostgreSQL thực và policy thật được kiểm tra riêng; chưa có GUI UAT. SQLite dùng `SQLITE_OPEN_READ_ONLY` độc lập cho file; không áp dụng kết luận PostgreSQL sang SQLite.

### R6 — [P1, inherited] History vẫn lưu plaintext password trong escape/dollar literal

**Vị trí:** `crates/core/src/application/query_service.rs:573–575`; redactor tại `crates/core/src/domain/audit.rs:224–226`. Đây là lỗ hổng tồn tại trước baseline; #599 đã che literal thông thường nhưng chưa che các dạng hợp lệ còn lại.

Redactor chỉ nhận dấu quote ngay sau `PASSWORD` và whitespace. PostgreSQL chấp nhận `PASSWORD E'...'` và dollar-quoted string, nên các dạng này lọt qua. Đã thực thi bằng `QueryService.execute` trên role tạm:

```sql
ALTER ROLE review_history_target PASSWORD E'fake_escape_secret'
```

Sau đó đọc bằng `QueryHistoryRepository.list` từ SQLite meta store: SQL vẫn chứa nguyên `fake_escape_secret`, `success=true`. Đây là secret giả của fixture, không phải credential người dùng. Test riêng còn cho thấy dollar quote không bị che và libpq string có ba `password=` chỉ che occurrence đầu.

**Hướng sửa:** dùng lexer nhận diện credential literal theo dialect (E/dollar quote, escape/comment cần thiết) và mọi occurrence của DSN key, hoặc không lưu statement nhạy cảm nếu không thể redact chắc chắn. Test phải assert payload thực đã lưu vào meta store.

**Evidence:** [service_repro.log](evidence/readiness-2026-11-26-feature-cluster-review/service_repro.log), [redactor log](evidence/readiness-2026-11-26-feature-cluster-review/json_history_repro.log). Engine PostgreSQL và nơi lưu SQLite được kiểm tra độc lập; SQLite PASSWORD DDL không áp dụng.

### R7 — [P2] Copy CSV bỏ luôn RFC-4180 quoting khi tắt formula guard

**Vị trí:** `crates/app/src/result_grid/result_grid_export.rs:77–84`. Caller: `result_grid_clipboard.rs`, `copy_row_as_csv` và `copy_all_as_csv`. Regression thuộc #593 (`67c8b593`).

`DelimitedSafety::Raw` hiện trả thẳng value trước bước quote, nên không chỉ bỏ prefix chống formula mà còn bỏ escaping CSV. Row hai cột `[1, "a,b"]` thành `1,a,b` (ba cột); newline trong cell thành row mới; quote không được escape. Header cũng đi qua nhánh này. File export ExcelSafe không đi qua early return nên không chịu cùng lỗi này.

**Hướng sửa:** giữ RFC-4180 quoting ở cả hai safety mode, chỉ bật/tắt formula guard. Copy một cell raw và Copy CSV là hai contract khác nhau. Test round-trip qua CSV parser với comma/newline/quote và column name có comma.

**Evidence:** [editor_stale_repro.log](evidence/readiness-2026-11-26-feature-cluster-review/editor_stale_repro.log), ba dòng CSV đầu. Chưa quan sát OS clipboard; helper source được trích nguyên và caller đã được đối chiếu. Xếp P2 vì đây là thao tác copy riêng, không tự mutate database.

## 5. Research / audit handoff

### Nguồn và kiểm chứng

Source date: **2026-11-26**, timezone Asia/Ho_Chi_Minh. Các reference source ở §4 và inventory đều thuộc Reviewed SHA; không dùng evidence release cũ để thay cho kiểm tra hôm nay.

| Lệnh thực sự chạy | Kết quả | Evidence |
|---|---|---|
| `git fetch --prune origin` và `git rev-list --left-right --count HEAD...origin/main` | exit 0, `0 0` | Quan sát trong tool output; local và remote cùng Reviewed SHA |
| `cargo test --workspace --locked` | **exit 0; 2.470 passed / 0 failed / 72 ignored** (tổng 27 summary, bao gồm doc-test summary) | [tests.log](evidence/readiness-2026-11-26-feature-cluster-review/tests.log) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | **exit 0**, không warning | [clippy.log](evidence/readiness-2026-11-26-feature-cluster-review/clippy.log) |
| `cargo +nightly fmt --all -- --check` | **exit 1**; nhiều file chưa đúng formatter, không tự format trong review | [fmt.log](evidence/readiness-2026-11-26-feature-cluster-review/fmt.log) |
| `bash scripts/check-ui-architecture.sh` | **exit 0**, PASS | [ui-rules.log](evidence/readiness-2026-11-26-feature-cluster-review/ui-rules.log) |
| Các harness `rustc --edition=2021 ... --extern ...` rồi chạy executable | Các bản cuối **exit 0**, in lại hành vi lỗi tại §4; exit 0 là harness chạy xong, không có nghĩa sản phẩm qua các acceptance expectation | [README](evidence/readiness-2026-11-26-feature-cluster-review/README.md) và các `.rs`/`.log` |

Compiler build/test/Clippy: `rustc 1.95.0 (59807616e 2026-04-14)`, `cargo 1.95.0`. PostgreSQL fixture: 18.6, aarch64 macOS. 72 ignored không được tính là pass. Một số integration test tự skip khi thiếu env/provider; exit/pass count của workspace không thay thế live evidence cho từng provider.

| Provider/surface | Runtime evidence trong lượt này |
|---|---|
| PostgreSQL | Tạm, loopback :55439; R1/R3/R4/R5/R6 có live evidence như ghi riêng |
| SQLite | Memory: QueryService Run-all và meta history; workspace suite có thêm SQLite tests. Chưa đi qua GUI hay qualify mọi open mode |
| MySQL | Source/test review của joined savepoints; không chạy live fixture |
| SQL Server | Không chạy live fixture |
| Native GUI | Chưa chạy/capture; không có tuyên bố đã kiểm chứng light/dark, hover, empty hay 3 viewport |

**Chưa chạy:** `cargo check --workspace` riêng (Clippy và test đã compile nhưng không ghi thành command check PASS), release build, benchmark/perf scan, cargo audit, GUI UAT, provider conformance matrix đầy đủ, CI/release workflow, baseline quality gates. Không sửa UI nên không có bộ ảnh nghiệm thu UI mới.

**Inference:** tác động từ stale resolver tới việc chọn sai SQL ở nút Run được suy ra từ caller/model contract và automated resolver evidence, chưa phải quan sát bấm nút trong GUI. Các phát hiện PostgreSQL nói trên là server/connector runtime thật, không phải suy từ SQLite. Các vùng “chưa xác nhận thêm finding” không đồng nghĩa đã qualify đầy đủ.

**Khuyến nghị:** xử lý R2 trước do có thể chọn nhầm SQL; sau đó R5/R6 về safety/secret và R1/R3/R4 về query/provider. R7 sửa riêng. Bổ sung regression test phản ánh đúng protocol và dữ liệu thật rồi chạy lại các gate và native GUI cho thay đổi tương ứng. Không tự hạ lifecycle release/feature thành COMPLETED; chưa tạo issue downstream trong lượt này.

## 6. Tổng kết (Vietnamese summary)

Đã fetch và review `main@fcc8f3605e4d0cf173d660bc79707ef683fae0ca` theo 7 cụm. Có 4 regression P1, 1 regression P2 và 2 lỗ hổng P1 còn tồn tại từ trước; verdict BLOCK. Workspace test và Clippy qua, UI architecture qua, formatter lỗi. Đã tái hiện độc lập trên SQLite memory/PostgreSQL tạm và lưu evidence. Chưa sửa sản phẩm, chưa commit/push; lượt tiếp theo cần sửa theo từng finding và thu đủ runtime/UI evidence trước khi chấp nhận.
