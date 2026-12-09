# Review feature và UI/UX — 2026-12-09

> Bản lưu đầy đủ của review feature/UI-UX đã thực hiện cho `main@8823bf3172fd4e869342ced7e6db6a7db8773bbd`. Tài liệu này ghi lại kết luận và giới hạn bằng chứng của review đó; việc tạo file không phải lần kiểm tra source, test hoặc GUI mới.

## 1. Claim

| Trường | Giá trị |
|---|---|
| Agent identity | Junie — feature/UI-UX review |
| Task state | Done |
| Baseline SHA | `8823bf3172fd4e869342ced7e6db6a7db8773bbd` |
| Branch / PR | `main`; không tạo PR trong lượt này |
| Phạm vi | Review theo cụm tính năng và heuristic UI/UX cho `db-pro-gpui`, đối chiếu source, plan và evidence đã có tại SHA nêu trên. |
| Ngoài phạm vi | Sửa source; review từng dòng toàn repository; chạy lại test/build; GUI UAT, visual capture, accessibility test hoặc provider runtime matrix mới. |

Đây là review theo cụm tính năng tại SHA trên, không phải tuyên bố đã đọc từng dòng toàn repository. Đánh giá UX dựa trên source và hồ sơ kiểm chứng; các ảnh được hồ sơ cũ dẫn tới đường dẫn `/home/vietis/...` không có trong môi trường review nên không được coi là ảnh đã kiểm tra trực tiếp.

## 2. Progress checkpoint

- [x] Đối chiếu trạng thái feature và migration từ các plan liên quan.
- [x] Tổng hợp feature coverage, critical user path, design-system audit và các rủi ro UX.
- [x] Ghi finding theo mức độ, nguồn, tác động, độ tin cậy và hướng xử lý.
- [ ] Runtime/provider matrix đầy đủ cho từng feature.
- [ ] Visual QA mới cho Light/Dark, active/hover/empty/loading/error và các viewport yêu cầu.
- [ ] Keyboard-only, focus order, screen reader và accessibility verification.
- Tests/build/runtime được chạy trong review gốc: **không chạy**; không có kết quả pass/fail mới được khẳng định ở đây.
- Phân loại regression so với baseline khác: **không thực hiện**. Các finding dưới đây mô tả trạng thái quan sát tại reviewed SHA, không được phân loại là introduced hay inherited.

### Executive diagnosis

Nền tảng có độ phủ tính năng tốt cho một IDE cơ sở dữ liệu chuyên dụng, đặc biệt ở SQL workbench, xem/chỉnh sửa bảng và kiểm soát các thao tác ghi. Tuy nhiên, **chưa thể gọi toàn bộ sản phẩm là feature-complete hoặc sẵn sàng chuyển hẳn sang GPUI**: `db-pro-native` vẫn là binary phát hành, `db-pro-gpui` là binary song song đang migration; checklist cutover còn mở.

Đánh giá UX ở mức source và hồ sơ kiểm chứng, không phải đánh giá trực tiếp ảnh hiện hành. Không chạy app hoặc test trong lượt review gốc, do đó không xác nhận tương tác, accessibility hay visual QA trên runtime của SHA này.

### Review tổng quan repository và release readiness

Phần này lưu thêm kết luận của review repository trước đó tại cùng SHA; đây là đánh giá kiến trúc, release/CI và một số luồng rủi ro, không phải review từng dòng toàn repository.

#### Đạt

- Kiến trúc Rust chia trách nhiệm tương đối rõ giữa `core`, `infrastructure`, `runtime`, `ui` và binary native; hướng native được tài liệu hóa nhất quán ở `docs/architecture/system-overview.md`.
- Có nhiều hàng rào chất lượng trong `ci.yml`: clean-code scan, kiểm tra kiến trúc UI, formatting, Clippy, tests và build; workspace cũng tổ chức unit tests trong thư mục `tests/` riêng.
- Một số bảo vệ quan trọng hiện diện trong source: PostgreSQL read-only dùng transaction `READ ONLY` (`crates/infrastructure/src/postgres/connector.rs:919-935`); từ khóa phân loại SQL được chuẩn hóa chữ hoa (`crates/core/src/domain/safety.rs:73-80`); và luồng đóng cửa sổ macOS đã có xử lý `NSApp terminate` (`crates/native-app/src/macos_quit.rs:16-61`). Đây là xác nhận source, không thay thế kết quả chạy tests/runtime.

#### Chưa đạt / rủi ro release

- **Release chưa được qualification tại SHA review.** `README.md:19-30` vẫn gắn readiness với candidate `85a7fa3…` và số liệu tests cũ. `docs/plans/active/v0.1.0-release-closeout/VERIFICATION.md:6-21` ghi freeze SHA cũ và còn trống các mục macOS compile, release pipeline, GUI smoke, runtime R-01. M2 đã có trong source, nhưng `docs/plans/active/macos-shutdown-crash/VERIFICATION.md:170-180` nói rõ kiểm thử đóng cửa sổ trên Mac vẫn bị block; vì vậy chưa thể kết luận bản sửa hoạt động trên máy Mac mục tiêu.
- **CI không tự chạy cho pull request.** `.github/workflows/ci.yml:3-6` chỉ khai báo `workflow_dispatch`; job `macos-compile` có tồn tại ở dòng 165-177 nhưng cũng không được kích hoạt tự động bởi PR. Workflow VPS review không thay thế build/test CI.
- **Tài liệu release không khớp code tại SHA review.** `docs/release/known-limitations.md:335-347` còn mô tả `eframe 0.36.2` và nói CI không có job macOS; trong khi `crates/native-app/Cargo.toml:26` dùng `eframe 0.38.0`, `Cargo.lock:103-105` có `accesskit_macos 0.27.2`, và `ci.yml` đã có job macOS. Kết luận cũ về R-01 cần được cập nhật bằng bằng chứng mới, không giữ nguyên như trạng thái hiện hành.
- **Không có kiểm chứng mới trong review gốc:** không chạy tests, build, scanner, provider runtime hay app GUI. Do đó không xác nhận pass/fail của HEAD; các kết quả được nêu trong tài liệu là bằng chứng lịch sử thuộc SHA tương ứng.

#### Ưu tiên nâng cấp

1. Chốt một candidate SHA mới; cập nhật đồng bộ `README.md`, `docs/release/*`, `docs/plans/STATUS.md` và plan closeout. Chỉ đóng R-01 sau khi kiểm thử trên Mac xác nhận đóng cửa sổ sạch, exit code 0 và state vẫn được lưu.
2. Bật `pull_request` cho các gate Linux/macOS, hoặc có chính sách branch protection bắt buộc một lần dispatch thành công trước merge; hiện trạng dispatch-only dễ để thay đổi lọt qua mà chưa có CI evidence.
3. Chạy lại quality gates theo `rust-toolchain.toml` hiện tại (`1.100.1`), các integration suites cho từng provider được hỗ trợ, audit dependency và release workflow trên cùng SHA; lưu lệnh, số liệu và artifact/checksum vào hồ sơ.

**Đánh giá tổng quan:** không xác nhận được lỗi P0/P1 mới trong các luồng source đã xem; tuy nhiên, trạng thái phát hành là **chưa xác minh**, không nên coi các dấu `PASS` của candidate cũ là bằng chứng cho HEAD mới.

### Evidence và giả định

- Các nhận định source và đường dẫn dưới đây áp dụng tại `8823bf3172fd4e869342ced7e6db6a7db8773bbd`.
- `docs/plans/active/gpui-kit-migration/VERIFICATION.md` có bằng chứng runtime/capture gần nhất ngày **2026-12-04**; đó không phải lần chạy lại trên SHA này.
- `crates/gpui-app/src/app/workspace_section.rs:9-24` liệt kê 13 workspace: Query, Builder, Files, Agent, Monitoring, Security, Server, Objects, Backup, Compare, Data, Tasks, Settings. `crates/gpui-app/src/app/workspace.rs:25-45` tạo panel theo connection.
- `docs/plans/active/gpui-kit-migration/PLAN.md:3-8, 24-35` ghi trạng thái `IMPLEMENTING` và điều kiện chưa cutover. `docs/plans/active/gpui-kit-migration/CHECKLIST.md:133-146` vẫn mở ma trận luồng, review độc lập và nhiều runtime gate.
- `CAPABILITY_MAP.md:14-34, 75-120` đặt Redis, MongoDB, ClickHouse, Elasticsearch, JDBC bridge, CLI/MCP và browser gateway trong roadmap; không nên hiểu đó là tính năng đã phát hành.

### Feature coverage

| Cụm tính năng | Đánh giá | Phần còn phải đóng |
|---|---|---|
| Kết nối và workspace | Có form tạo/sửa, test/save, tùy chọn TLS/SSH, thông tin môi trường, chuyển nhiều connection và cảnh báo khi ngắt workspace có thay đổi. `workspace_lifecycle.rs:42-79` còn chặn ngắt khi tác vụ liên quan đang chạy. | Checklist vẫn yêu cầu kiểm chứng tạo/test/sửa riêng PostgreSQL và SQLite, thông tin xác thực, lỗi provider và khôi phục workspace; file picker native cũng chưa được kiểm chứng trong một số luồng. |
| SQL workbench | Bộ tính năng mạnh: nhiều query tab, format/undo, completion, bind parameters, history/saved queries/folders, schema context, chạy script, hủy và transaction. `view.rs:55-76`, `keyboard.rs:9-46`; có guard khi đóng tab bẩn hoặc đang có transaction. | Runtime evidence tập trung ở SQLite và một phần PostgreSQL; MySQL/Oracle và vòng đời session/transaction chưa đủ ma trận. Completion trên nhiều provider, metadata migration và loading/error states còn pending. |
| Schema, table và ER | Có searchable/virtualized schema directory, table structure, phân trang, filter, sort theo kiểu dữ liệu, staged typed edits, conflict recovery và ER neighborhood có lưu vị trí. `schema_overview_view.rs:15-57`; `table_data_edit_view.rs:20-63`. | Đây là neighborhood diagram giới hạn chứ không phải full-schema canvas. PostgreSQL/Oracle có bằng chứng từng lát; toàn bộ edit/error/empty/loading và Light/Dark/viewport matrix vẫn chưa khép. |
| Kết quả và export | Có bảng kết quả, lọc, sort theo kiểu dữ liệu, cell/record inspector, chart và nhiều format export. | Sort trên grid chưa được phản ánh vào file export; xem P2 bên dưới. Hồ sơ cũng ghi charts hiện mới có Bar/Line/Area và dùng tối đa 40 hàng. |
| Data tools | Có CSV import, synthetic data, masked export, schema/row compare và table copy; ghi được đưa qua transaction/confirmation. `data_tools/write_view.rs:17-52` cho xem SQL và target trước khi chạy. | Runtime coverage mới từng phần trên SQLite/PostgreSQL; file dialog, keyed row diff, migration handoff và nhiều trạng thái/provider vẫn mở. `Replace existing` còn rủi ro dữ liệu P1. |
| Admin và database objects | Monitoring, Security/RLS, server settings/audit, objects và backup/restore đều có panel; một số capability được giới hạn rõ theo provider, ví dụ PostgreSQL-only ở `server_admin/view.rs:88-115`. | Admin mutations, backup/restore, RLS policy flows và routine debug chưa được kiểm chứng đầy đủ. `FINDINGS.md:452-454` còn ghi probe routine thất bại với role PostgreSQL thông thường. |
| Agent | Có luồng xác nhận, hủy, patch preview/apply/revert và bảo vệ khi document thay đổi; `agent/document.rs:22-35, 38-59`. | Chưa có live Agent run/patch evidence trong hồ sơ ngày 04-12 do không có API key. Context ban đầu chỉ có connection và SQL hiện hành; schema, selection, referenced tables, FK, diagnostics và result summary đang để trống (`agent/actions.rs:57-69`). |
| Tasks, Files, Settings | Source hiện có saved task editor, scheduler, run history, Files/Git và settings như theme, ngôn ngữ, motion, editor/grid, keybindings. | Nhiều tính năng chưa có runtime evidence gần đây; phần hồ sơ task/file-dialog cần cập nhật để phản ánh source hiện tại. Settings và nhiều surface GPUI chưa được kiểm tra keyboard-only/screen reader. |

**Provider maturity không đồng đều:** tài liệu có bằng chứng rộng hơn cho SQLite, một số luồng PostgreSQL và một phần Oracle; MySQL/SQL Server còn nhiều cổng transaction/provider. Mọi feature cần được đánh dấu riêng supported/partial/unsupported/pending cho từng provider; không suy luận từ test provider khác.

### Critical user path

1. **Tạo kết nối → vào workspace:** form nhiều tùy chọn là lợi thế cho power user; nhưng vì đây là điểm vào sản phẩm, test/save/edit và lỗi provider cần có evidence hiện hành trước khi gọi workflow đã đóng.
2. **Viết/chạy SQL → xử lý kết quả:** đây là tuyến mạnh nhất. Shortcut, cancel, history và tab-local state giảm ma sát; destructive confirmation và transaction-close guard giảm rủi ro.
3. **Từ schema → xem/chỉnh sửa hàng:** staged changes, PK identity, read-only gate, conflict recovery và Discard/Reload là những quyết định UX tốt. Tuy nhiên, người dùng cần biết rõ provider/cột nào được phép chỉnh và outcome nào chưa xác định.
4. **Copy/export dữ liệu:** hiện có mismatch giữa thứ tự đang nhìn thấy và thứ tự export; thao tác copy table có thể tác động dữ liệu ngoài các cột từ nguồn.
5. **Tìm các công cụ phụ:** 13 khu vực được dồn vào activity rail icon-only; command palette có hỗ trợ nhưng không thay thế hoàn toàn nhãn/navigation rõ ràng cho người mới.

## 3. Implementation handoff / review request

n/a — không sửa source sản phẩm, không tạo test, không commit/push. File này chỉ lưu lại report review và không thay thế một review độc lập.

| Trường | Giá trị |
|---|---|
| Exact SHA | `8823bf3172fd4e869342ced7e6db6a7db8773bbd` |
| Commit list | Không có commit mới trong lượt ghi báo cáo này |
| File / surface inventory | `docs/release/2026-12-09-feature-ui-ux-review.md` — bản lưu các nhận định feature/UI-UX trước đó |
| Acceptance mapping | Yêu cầu “write to file all above” → lưu toàn bộ phần kết luận, feature coverage, finding, đề xuất và handoff trong tài liệu này |
| Commands and counts | Trước khi ghi: `git status --short --branch` → `## main...origin/main`, exit 0; `git rev-parse HEAD` → SHA ở trên, exit 0. Sau khi ghi: `git status --short` → file báo cáo mới là file duy nhất được thêm; kiểm tra whitespace bằng `awk '/[ \t]+$/{...}'`, exit 0. Không chạy test/build. |
| CI run IDs / status | Không chạy |
| Known limitations | Không có GUI/visual evidence mới; report phản ánh giới hạn review gốc và không qualify release/cutover. |
| Migrations / config implications | Không có |
| Out-of-scope changes | Không thay đổi source, feature, plan status hoặc evidence runtime. |

## 4. Review outcome

| Trường | Kết quả |
|---|---|
| Reviewed SHA | `8823bf3172fd4e869342ced7e6db6a7db8773bbd` |
| Verdict | **BLOCK** đối với tuyên bố feature-complete hoặc GPUI cutover; không phải verdict trên một diff code mới |
| Findings tại SHA | P0=0, P1=1, P2=5; phân loại introduced/inherited không được thực hiện |
| CI disposition | Không chạy trong review gốc và không chạy khi lưu báo cáo |
| Next tasks unblocked | Chốt semantics `Replace existing`; sửa contract export; reconcile feature/provider matrix; hoàn thiện UX/i18n; thu Agent/accessibility/runtime evidence. |

### P1 — `Replace existing` có thể xóa dữ liệu chỉ có ở bảng đích

- **Evidence:** `crates/gpui-app/src/data_tools/copy.rs:26-28, 112-116` nói Replace thực hiện delete/insert và cảnh báo target-only columns cùng cascade. Finding mở tại `docs/plans/active/gpui-kit-migration/FINDINGS.md:448-450`; `VERIFICATION.md:1029-1037` ghi test PostgreSQL 18 đã làm cột `numeric` chỉ có ở đích thành `NULL`. Cascade children được suy ra từ SQL shape, chưa được tái hiện.
- **Impact:** người dùng có thể mất dữ liệu ngoài các cột định copy; cảnh báo hiện có giảm rủi ro nhưng không thay đổi semantics.
- **Root cause:** `Replace existing` được triển khai bằng xóa hàng khớp rồi chèn các cột nguồn, thay vì update các cột tương ứng.
- **Recommendation:** ưu tiên chuyển sang `UPDATE` theo conflict key để giữ target-only columns; nếu chủ đích là delete/recreate, đổi tên action cho đúng semantics, hiển thị rõ tác động/cascade và thêm xác nhận tăng cường. Giữ finding mở tới khi có quyết định và kiểm chứng.
- **Confidence:** cao với target-only column (evidence PostgreSQL được ghi trong plan); trung bình với cascade (chưa tái hiện).

### P2 — Export file không theo thứ tự đang hiển thị sau khi sort

- **Evidence:** `results_view.rs:517-520, 629-638` tạo thứ tự sort riêng cho grid. `export.rs:242-271` lấy raw `active_result_set`; `export.rs:98-112` serialize `result.rows` theo thứ tự gốc. `CHECKLIST.md:152` cũng ghi CSV vẫn dùng fetch order.
- **Impact:** người dùng sort rồi export có thể nhận dữ liệu theo thứ tự khác màn hình, gây nhầm khi so sánh hoặc chuyển tiếp dữ liệu.
- **Root cause:** export nhận `UiQueryResult` gốc thay vì snapshot hàng đã sort/visible.
- **Recommendation:** truyền snapshot hiển thị (và lọc nếu contract là export view hiện tại) vào exporter; nếu muốn export raw result, đặt nhãn/tuỳ chọn tách biệt và kiểm thử cả hai contract.
- **Confidence:** cao.

### P2 — Điều hướng icon-only làm giảm khả năng tìm thấy 13 khu vực

- **Evidence:** `workspace_section.rs:9-24` có 13 mục; `activity_rail.rs:15-31, 48-61, 91-100` chia nhóm trên/dưới trong rail 48 px, mỗi mục chỉ có icon và tooltip.
- **Impact:** người mới phải học ý nghĩa biểu tượng hoặc hover từng nút; các mục như Objects/Server/Data/Compare khó phân biệt nếu không có ngữ cảnh. Tooltip và command palette có giảm nhẹ vấn đề.
- **Root cause:** tối ưu chrome theo IDE expert trước khi cung cấp đủ nhãn/hierarchy thường trực.
- **Recommendation:** giữ rail gọn nhưng cho phép expand/hover-to-label, bổ sung category label hoặc tên mục khi sidebar mở; bảo đảm command palette hiện shortcut và mô tả tác vụ, không chỉ tên section.
- **Confidence:** trung bình; cần kiểm thử discoverability với người dùng mục tiêu.

### P2 — Ngôn ngữ khai báo năm lựa chọn nhưng nhiều luồng vẫn trộn tiếng Anh

- **Evidence:** `app/i18n.rs:5-15` hỗ trợ English, Vietnamese, Chinese, Japanese và Korean. Tuy vậy, `agent/view.rs:56`, `data_tools/write_view.rs:21` và `security/view.rs:93` có nội dung UI viết cố định bằng tiếng Anh.
- **Impact:** người dùng chọn tiếng Việt hoặc ngôn ngữ khác gặp giao diện trộn ngôn ngữ ngay trong query/agent/admin, làm giảm hiểu cảnh báo và cảm giác hoàn chỉnh.
- **Root cause:** i18n có cơ chế/catalog nhưng không phải mọi panel dùng `tr(...)` và locale keys.
- **Recommendation:** chuyển toàn bộ chuỗi user-facing trong panel lên locale catalog; bổ sung kiểm tra key completeness, đặc biệt cho validation, destructive confirmation, loading/error/empty và provider unsupported messages.
- **Confidence:** cao cho các ví dụ; chưa đo toàn bộ chuỗi của mọi màn hình.

### P2 — Context ban đầu của Agent còn nghèo và tính năng chưa được live-verify

- **Evidence:** `agent/actions.rs:57-69` gửi current SQL/connection nhưng để trống schema, selection, bảng tham chiếu, FK, diagnostics và kết quả. `VERIFICATION.md:987-989` ghi mới kiểm tra mở panel, chưa xác minh submit/patch/apply/revert.
- **Impact:** đề xuất có thể thiếu bối cảnh cụ thể của truy vấn; chưa có bằng chứng cho trải nghiệm thực tế từ prompt tới patch có thể hoàn tác.
- **Root cause:** context builder chưa gom state/schema hiện hành vào request; không có API key trong lượt runtime trước.
- **Recommendation:** thêm context có kiểm soát và hiển thị cho người dùng những dữ liệu sẽ gửi; runtime test ask, tool activity, patch stale, approve/revert, cancel và lỗi provider trên fixture cô lập trước khi xem là feature sẵn sàng.
- **Confidence:** cao về payload hiện tại; trung bình về mức ảnh hưởng thực tế vì Agent có thể gọi tool đọc schema.

### P2 — Hồ sơ migration không đồng nhất với source/checklist mới hơn

- **Evidence:** `CHECKLIST.md:29` ghi đã lưu `Success/Failed/Cancelled`, còn `FINDINGS.md:18-21` vẫn ghi query history không phân biệt cancelled. `FINDINGS.md:34-38` vẫn mở PostgreSQL schema selector dù `CHECKLIST.md:41` ghi đã runtime-verify PostgreSQL schema context. `CHECKLIST.md:153` nói scheduler/edit/run-history chưa port, trong khi source có `saved_tasks/scheduler.rs`, `saved_tasks/editor_view.rs`, `saved_tasks/view.rs`.
- **Impact:** reviewer không thể biết chính xác feature nào đã hoàn tất, đã có source nhưng chưa runtime-test, hay thực sự còn thiếu; dễ đóng/mở sai gate cutover.
- **Root cause:** nhiều nhật ký theo lát cắt chưa được reconcile với trạng thái feature hiện tại và SHA.
- **Recommendation:** hợp nhất thành một provider × workflow × state matrix; mỗi hàng có source SHA, automated result, runtime evidence và disposition. Đánh dấu rõ “implemented / runtime-verified / pending”, cập nhật hoặc supersede finding cũ.
- **Confidence:** cao.

## 5. Research / audit handoff

### Design-system audit

- **Điểm mạnh:** native `crates/ui` có component-first rules trong `RULES.md:3-5, 31-51`; `DbProTheme` dùng semantic tokens. GPUI dùng GPUI Kit controls và theme preset riêng tại `crates/gpui-app/src/app/theme.rs`; phù hợp quy tắc theme riêng cho GPUI. Có light/dark, typography UI/mono, toolbar, tabs, resizable panels, status/notification surfaces.
- **Hướng thiết kế phù hợp sản phẩm:** query/editor/data grid là trọng tâm, schema overview được virtualize, ER neighborhood bị giới hạn để tránh canvas quá tải. Đây là quyết định tốt cho IDE dữ liệu, không áp dụng máy móc card/whitespace của consumer UI.
- **Rủi ro hệ thống:** hai toolkit có theme/component layer riêng trong thời gian migration; cần acceptance so sánh để không tạo hai sản phẩm có ngôn ngữ thị giác khác nhau. Mọi nhận xét về alignment, độ tương phản thực tế, density và hover/focus cần ảnh/runtime mới; source không đủ để kết luận visual polish.

### State, content và accessibility gaps

- Có query success/error/loading/empty/cancel và destructive confirmation evidence trên một số provider; checklist vẫn để mở state matrix cho connection, schema, row edit, admin và file dialogs.
- Có keybinding catalog, command palette, shortcut thực thi query và nhãn cho SQL editor; nhưng keyboard-only, focus order/restoration, screen reader, contrast đo thực tế và accessibility native chưa được xác minh trên UI chạy.
- Một số thông báo thành công/lỗi hiển thị inline, nơi khác qua toast; hồ sơ migration ghi notification parity chưa hoàn tất. Cần thống nhất thông tin “đã xảy ra gì / kết quả có chắc chắn không / bước tiếp theo là gì”, nhất là mutation timeout/unknown outcome.
- Không có user research/analytics hoặc competitor references trong phạm vi review này; kết luận discoverability là heuristic, không phải kết quả usability test.

### Keep

- Giữ `db-pro-native` làm binary phát hành cho tới khi GPUI vượt qua feature/provider/runtime gates.
- Giữ staged edits, optimistic conflict detection, explicit Apply/Discard và read-only/capability gates; đây là chất lượng cốt lõi cho database IDE.
- Giữ query tab-local state, dirty-close confirmation, cancel và transaction guard; giữ schema directory virtualized và ER neighborhood bounded.
- Giữ cảnh báo cụ thể cho `Replace` trong lúc chốt lại semantics; không bỏ confirmation để làm luồng ngắn hơn.

### Change plan và handoff

1. **Đóng P1 dữ liệu:** quyết định semantics của table copy `Replace`, sửa tại core nếu cần, thêm regression test và runtime test PostgreSQL/SQLite riêng.
2. **Sửa contract export:** export theo thứ tự/view đang hiển thị hoặc đưa lựa chọn raw-vs-visible vào giao diện; test sort + filter + export.
3. **Lập lại feature/provider matrix:** đối chiếu source sau `2026-12-04`, runtime gaps và các finding cũ; không cutover khi còn P1/provider hoặc trạng thái `RUNTIME_VERIFY`.
4. **Giảm ma sát UX:** tăng discoverability của activity rail và hoàn thiện localization cho luồng thường dùng/cảnh báo quan trọng.
5. **Xác minh Agent và accessibility:** dùng database/credentials giả lập, kiểm tra live flow; thực hiện keyboard/focus/screen-reader và state matrix ở các kích thước/theme yêu cầu.

Các điểm mở đầu cho công việc tiếp theo:

- Table copy: `crates/core/src/application/table_copy.rs`, `crates/gpui-app/src/data_tools/copy.rs`, tests tương ứng và runtime fixtures PostgreSQL/SQLite.
- Export/sort: `crates/gpui-app/src/query_workbench/results_view.rs`, `crates/gpui-app/src/query_workbench/export.rs`, `crates/gpui-app/src/query_workbench/tests/export_tests.rs`.
- Điều hướng/i18n: `crates/gpui-app/src/app/activity_rail.rs`, `crates/gpui-app/src/app/workspace_section.rs`, `crates/gpui-app/locales/{en,vi,zh,ja,ko}.yml` và các panel có copy hard-coded.
- Agent: `crates/gpui-app/src/agent/actions.rs`, `crates/gpui-app/src/agent/document.rs`, phần render confirmation trong `crates/gpui-app/src/agent/`.
- Evidence: reconcile `docs/plans/active/gpui-kit-migration/{CHECKLIST,FINDINGS,VERIFICATION}.md` theo SHA mới; không coi capture ở đường dẫn ngoài repo là bằng chứng có thể tái kiểm tra nếu artifact không được lưu/đính kèm.

### Nguồn, phân loại và giới hạn kiểm chứng

- **Source date:** 2026-12-09 cho bản ghi này; các nhận định được chuyển từ review trước đó tại SHA nêu ở §1, không phải một lần kiểm tra source mới trong thao tác lưu file.
- **Source references:** `CAPABILITY_MAP.md`; `RULES.md`; `docs/plans/active/gpui-kit-migration/{PLAN,CHECKLIST,FINDINGS,VERIFICATION}.md`; các file source được trích tại §2 và §4.
- **Factual findings:** mô tả code/plan được gắn với SHA `8823bf3172fd4e869342ced7e6db6a7db8773bbd`; line anchors là tại SHA đó.
- **Inference:** rủi ro mất dữ liệu ở target-only columns có evidence PostgreSQL được plan ghi lại; cascade là suy luận từ SQL shape và chưa tái hiện. Discoverability là heuristic; chưa có usability study. Ảnh hưởng của context Agent là suy luận từ payload hiện tại, có bất định vì Agent có thể gọi tool đọc schema.
- **Provider impact:** SQLite, PostgreSQL, Oracle, MySQL và SQL Server có trạng thái trưởng thành/evidence khác nhau; không suy luận hành vi của provider này từ provider khác. Cụ thể, P1 table-copy có bằng chứng PostgreSQL cho cột `numeric`; cascade chưa tái hiện; cần chạy PostgreSQL và SQLite độc lập khi xử lý.
- **Runtime testability:** review gốc không chạy app/test; chưa có bằng chứng mới cho tương tác, accessibility, visual states hoặc ba viewport. Bằng chứng runtime trong `VERIFICATION.md` gần nhất được ghi ngày 2026-12-04 và không đại diện cho lần chạy lại.
- **Unresolved:** quyết định semantics của `Replace existing`; export contract raw-vs-visible; trạng thái thực của các feature trong checklist cũ; mức discoverability với người dùng; live Agent flow và accessibility; provider/state coverage đầy đủ.
- **Decision / recommendation:** không coi GPUI là feature-complete/cutover-ready cho tới khi đóng P1 và các runtime/provider gates cần thiết; duy trì `db-pro-native` là binary phát hành trong thời gian migration.

## 6. Tổng kết (Vietnamese summary)

Đã lưu đầy đủ review feature/UI-UX tại `main@8823bf3172fd4e869342ced7e6db6a7db8773bbd`: feature coverage, critical paths, design-system audit, 1 finding P1, 5 finding P2, giới hạn evidence và kế hoạch handoff. Chưa chạy lại source, test, app hoặc visual capture trong lượt ghi tài liệu này; GPUI vẫn chưa đủ bằng chứng để tuyên bố feature-complete hoặc thay binary native phát hành. Việc tiếp theo là chốt semantics `Replace`, đồng bộ export và feature/provider matrix, rồi thu runtime, accessibility và visual evidence theo các gate hiện hành.