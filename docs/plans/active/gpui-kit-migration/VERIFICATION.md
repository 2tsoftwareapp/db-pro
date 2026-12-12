# Verification

## Đã chạy

- `cargo +1.100.1 check --workspace --locked`: PASS, exit 0 sau khi thêm GPUI Kit và cập nhật lockfile.
- `cargo +1.100.1 clippy --workspace --all-targets --locked -- -D warnings`: PASS, exit 0.
- `cargo +1.100.1 build --release --locked -p db-pro-native`: PASS, exit 0.
- `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 build --locked -p db-pro-gpui`: PASS, exit 0. Symlink tạm dùng vì host thiếu linker name `libxkbcommon-x11.so`; không thay đổi cài đặt hệ thống.
- `cargo +nightly fmt -p db-pro-gpui -- --check`: PASS.
- Chạy binary GPUI qua Xvfb và quan sát Light/Dark ở 1280×800, 1440×900, 1920×1080. Ảnh lưu tại `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-first-shell-<size>-<theme>.png`.
- Kiểm tra lại ngày 2026-12-02: Rust stable mới nhất là `1.100.1` ([release chính thức ngày 2026-11-27](https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/)); GPUI Kit mới nhất là `0.12.0` ([releases chính thức, phát hành ngày 2026-11-30](https://gpui-kit.com/releases/)).

## Chưa chạy

- `cargo test --workspace`: chưa chạy.
- `cargo +nightly fmt --all -- --check`: FAIL do diff format ở nhiều file ngoài thay đổi này; chỉ format package mới.
- Tương tác native qua desktop compositor; Xvfb capture xác minh rendering, không xác minh input, focus, accessibility hoặc window-manager behavior.
- Database query/provider checks: chưa chạy. GPUI đã nối runtime cho `ListConnections`, nhưng lát này chưa thực thi SQL trên PostgreSQL hoặc SQLite.

Không dùng compile spike làm bằng chứng runtime; chưa kết luận lát cắt UI hoàn tất.


## Lát adapter runtime (worktree trên HEAD `72a3ab4c4015afa20518e836f07054a1faf71efe`)

- `cargo +1.100.1 check -p db-pro-ui-adapter --offline`: PASS.
- `cargo +1.100.1 check -p db-pro-native -p db-pro-gpui --locked --offline`: PASS sau khi dọn cache trung gian build hết dung lượng; binaries trong `target/` được giữ.
- `cargo +nightly fmt --check -p db-pro-ui-adapter` và `git diff --check`: PASS. Native files được format riêng; package-wide fmt của native vẫn có drift cũ trong `main_tests.rs`, không thuộc lát này.
- Command/event translator và các test source đi cùng đã chuyển từ `db-pro-native` sang `crates/ui-adapter`; native shell hiện gọi facade adapter. Chưa chạy test.
- Chưa chuyển worker/event pump hoặc xác minh luồng database từ GPUI; không có bằng chứng runtime/provider mới trong lát này.


## GPUI connections slice (worktree based on HEAD `72a3ab4c4015afa20518e836f07054a1faf71efe`)

- `cargo +1.100.1 check -p db-pro-native -p db-pro-gpui --locked --offline`: PASS, exit 0.
- `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 build --locked --offline -p db-pro-gpui`: PASS, exit 0.
- `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 build --release --locked --offline -p db-pro-native -p db-pro-gpui`: PASS, exit 0. Build đầu tiên thiếu linker name `libxkbcommon-x11.so` trong môi trường mặc định; chạy lại với symlink tạm trong `LIBRARY_PATH` đã thành công.
- Runtime launch on Xvfb with a fresh `DB_PRO_DATA_DIR` completed a real `ListConnections` round-trip; the UI reached `No saved connections`. The launch log reported the expected debug keyring setting.
- Light and Dark empty-state captures are in `/home/vietis/.agents/outputs/db-pro/artifacts/`: `gpui-kit-connections-1280x800-{light,dark}.png`, `gpui-kit-connections-1440x900-{light,dark}.png`, `gpui-kit-connections-1920x1080-{light,dark}.png`.
- Captures confirm the rendered empty state only. Loading/error visual timing, hover, keyboard focus/accessibility, and desktop-compositor behavior remain unverified. No PostgreSQL/SQLite query ran; the surface lists local connection metadata only.
- `cargo test` was not run.

## GPUI connection editor checkpoint (2026-12-02)

- `rustup run nightly rustfmt --edition 2021 --config skip_children=true` on the changed Rust files: PASS.
- `cargo +1.100.1 check -p db-pro-native -p db-pro-gpui --locked --offline`: PASS, exit 0.
- `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 build --release --locked --offline -p db-pro-gpui -p db-pro-native`: PASS, exit 0.
- `git diff --check`: PASS.
- Xvfb runtime captures of the new-connection form were visually inspected at 1280×800, 1440×900 and 1920×1080, Light and Dark. Files: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-connection-editor-<size>-<theme>.png`. Xvfb needed `WAYLAND_DISPLAY`, `XDG_SESSION_TYPE` and `GDK_BACKEND` unset to force the app onto the virtual X11 display.
- Screenshot SHA-256: `1280x800-dark` `9be8cb879129160235e493382c4b5be5808bc57f6b2c5e6328e09567dda28e01`; `1280x800-light` `9d59a7fa84f3ad0a4a43ded0635ca6424143c71c6d46b3ada2e1e0509ffebe5b`; `1440x900-dark` `73118024fce1699e05f9d99008b92d2613ac8a817af306cd74be52a30fa3198a`; `1440x900-light` `fe4e3130243a32e692d5f09b7d3194a79c711bc328ca155090027a024e3d3300`; `1920x1080-dark` `f4363bfe78ee01150a42cd57f728a57703120e39179d611f8db450db6da7ef94`; `1920x1080-light` `ff27553243f394a42b65f784162e6d9efef5c4acf9b46e4df126d5a1053173e0`.
- Form capture verifies rendering only. No input automation, edit round-trip, connection test/save, PostgreSQL/SQLite provider operation, loading/error capture or accessibility check was run. `cargo test` was not run.
- Connection editing fetches `ConnectionConfig` through the worker; the UI adapter maps config fields while blanking database and SSH secrets. Existing non-form values that the native editor also defaults (query timeout, max rows, color) are not claimed preserved.

## GPUI query workbench checkpoint (2026-12-02)

- `rustup run nightly rustfmt --edition 2021 --config skip_children=true crates/protocol/src/task_bridge.rs crates/protocol/src/lib.rs crates/gpui-app/src/main.rs crates/gpui-app/src/query_workbench.rs`: PASS.
- `cargo +1.100.1 check -p db-pro-gpui -p db-pro-native --locked --offline`: PASS, exit 0.
- `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 build --release --locked --offline -p db-pro-gpui -p db-pro-native`: PASS, exit 0.
- `git diff --check`: PASS. No tests were run.
- Runtime SQLite verification used a temporary database and isolated `DB_PRO_DATA_DIR` under `/tmp`: saved connection opened through `Connect`; `SELECT id, name FROM demo ORDER BY id;` returned `alpha` and `beta`; invalid SQL showed a statement error; destructive `DROP TABLE demo;` displayed an exact-SQL confirmation; canceling it left the table queryable; a long recursive SELECT was canceled and the UI reached `Query cancelled`.
- Light/Dark normal success captures at 1280×800, 1440×900 and 1920×1080: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-query-workbench-<size>-<theme>.png`.
- 1280×800 Light captures cover SQL success, SQL error, destructive confirmation, canceled confirmation followed by a successful SELECT, and canceled long query: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-query-*-1280x800-light.png`.
- Query normal/error/empty/loading/cancelled captures were also visually inspected at all three sizes in Light/Dark: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-query-<state>-<size>-<theme>.png`. Destructive-confirmation visuals are only captured at 1280×800 Light.
- PostgreSQL query runtime and provider error semantics were not verified. UI input was driven in Xvfb; desktop compositor, accessibility, and keyboard-only flows were not verified.
- Query editor is a first working slice only. History, saved-query updates/deletes/folders, multiple editor tabs, schema/session selection, bound-parameter UI, SQL formatting/completion/prediction, row-limit controls, and richer result actions remain unmigrated.

## GPUI saved-query slice (2026-12-02)

- Changed code is split into `crates/gpui-app/src/query_workbench.rs`, `crates/gpui-app/src/query_workbench/saved_queries.rs` and `crates/gpui-app/src/query_workbench/view.rs`; all are below 400 lines.
- `cargo +1.100.1 check -p db-pro-gpui -p db-pro-native --locked --offline`: PASS, exit 0.
- `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 build --release --locked --offline -p db-pro-gpui`: PASS, exit 0.
- `rustup run nightly rustfmt --edition 2021 --config skip_children=true --check` on the three query files: PASS; `python3 tools/cc-scan.py` on those files: 100/100, zero findings; `git diff --check`: PASS.
- SQLite runtime round-trip in isolated `/tmp/db-pro-gpui-query-runtime`: saved `SELECT 42 AS saved_value;` as `SQLite Saved Select`; reloaded the list; changed the editor to different SQL; selected the saved item and confirmed the editor restored the saved SQL; ran it and observed one row with value `42`.
- Final release-binary round-trip in isolated `/tmp/db-pro-gpui-query-empty-runtime`: saved `SELECT 84 AS final_build_check;` as `SQLite Final Build`, changed the editor, reopened the saved item and ran it; the GPUI result grid showed one row with value `84`.
- Empty-list, populated-list and save-validation-error UI captures were visually inspected at 1280×800, 1440×900 and 1920×1080 in Light and Dark. Files: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-saved-query-<state>-<size>-<theme>.png`; contact sheets are alongside them. The 1280×800 Light captures also show the loaded SQL/result and a validation error while retaining the saved-query item.
- The saved-query loading label is implemented but its brief async state was not captured reliably. Query-execution loading remains covered by the earlier query checkpoint. Xvfb does not verify compositor behavior, accessibility or keyboard-only navigation. PostgreSQL saved-query runtime was not verified; no tests were run.
- UX review: the save action is adjacent to the editor, query items remain available alongside validation errors, and the editor retains its 260 px height. The surface still lacks editing/deleting/folder management and query history.

## GPUI query-history slice (2026-12-02)

- `cargo +1.100.1 check --locked --offline -p db-pro-gpui -p db-pro-native`: PASS, exit 0.
- `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 build --release --locked --offline -p db-pro-gpui`: PASS, exit 0.
- `rustfmt +nightly --edition 2024 --check` on `history.rs`, `query_workbench.rs`, `view.rs`, and `event_router.rs`: PASS. `git diff --check`: PASS. `python3 tools/cc-scan.py` on GPUI history/workbench/view/protocol and native event routing: 100/100, no findings.
- `cargo +nightly fmt --all -- --check` was also run and failed on formatting differences across pre-existing workspace files outside this slice; those files were left unchanged.
- SQLite runtime with isolated `DB_PRO_DATA_DIR`: GPUI loaded 26 persisted history entries; running the saved `SELECT 84 AS final_build_check;` refreshed the count to 27; replaying that history entry refreshed it to 28 and returned one row (`84`). Replay closed the expanded panel and returned to the editor/results flow.
- Populated, empty and history-load-error states were visually inspected at 1280×800, 1440×900 and 1920×1080 in Light/Dark. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-query-history-{populated,empty,error}-<size>-<theme>.png`. Empty used an isolated metadata copy with no history; error used a malformed persisted history ID to exercise the visible runtime error path. No loading frame was captured because the local response completed before a stable capture.
- PostgreSQL history/query behavior, hover and keyboard-only accessibility, and desktop compositor behavior remain unverified. No tests were run.

## GPUI saved-query management slice (2026-12-02)

- Source snapshot: HEAD `72a3ab4c4015afa20518e836f07054a1faf71efe`; current source blob hashes: `query_workbench.rs` `86cfe4a9dbbc1ef3f055938e07e66fc7f5fc3022`, `saved_queries.rs` `bd9cba10989fbcdc78015e39798e83c064b4d436`, `saved_queries/view.rs` `8095339346c91a947bad54d4751b15fcd3f7a0bd`.
- `cargo +1.100.1 check --locked --offline -p db-pro-gpui -p db-pro-native`: PASS, exit 0. `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 build --release --locked --offline -p db-pro-gpui`: PASS, exit 0.
- `rustfmt +nightly --edition 2024 --check` on the three changed query files and `git diff --check`: PASS. `python3 tools/cc-scan.py` on those files: 100/100, zero findings. A first format check with edition 2021 reported ordering differences; the project slice uses edition 2024 and its check passed. No tests were run.
- SQLite runtime in isolated `/tmp/db-pro-gpui-query-empty-runtime`: renamed the saved query, observed `Renamed saved query`; invoked Delete, observed confirmation containing the query name; confirmed deletion, observed `Deleted saved query` and `No saved queries for this connection.` PostgreSQL was not verified.
- Runtime captures for populated, rename form, rename validation error, delete confirmation and empty list were visually inspected at 1280×800, 1440×900 and 1920×1080, Light/Dark. Files: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-saved-query-management-{populated,rename,rename-error,delete-confirm,empty}-<size>-<theme>.png`; contact sheets are beside them. The validation-error state shows `Enter a name for this saved query.`
- UX review: rename is inline on the saved-query row; deletion requires confirmation that names the query. This keeps routine editing direct and makes the destructive action explicit. Captures establish rendering only; keyboard-only/accessibility and desktop-compositor behavior remain unverified. No stable loading capture was collected.
- Remaining gates: PostgreSQL runtime verification (P1), folders and broader query parity, independent review, and eventual migration/cutover. Keep lifecycle `IMPLEMENTING`.

## GPUI saved-query folder increment (2026-12-02)

- Source snapshot: baseline HEAD `72a3ab4c4015afa20518e836f07054a1faf71efe`; source blobs: `query_workbench.rs` `7955f115a29b46c4b9a00b88cafee684e1322d65`, `saved_queries.rs` `ae31afbe4677de5c4608738970440c21f6dbe8dd`, `saved_queries/view.rs` `b15df3ca3ddf80c725942f0bb478808ec15a37de`, `saved_queries/query_rows.rs` `294f3d546918a24ab9174ef178dfb5e2e5ac1ff5`, `saved_queries/mutations.rs` `dcf465953a8607ef5164db5ada9ce54ed99fc9f6`, `saved_queries/folders.rs` `ceab2a5e0fbcc64ab8a5a4d3414413dd7b1218a3`, `saved_queries/folders/view.rs` `1e117fb81db512751c73ebec0f0f8e0de02def58`.
- `cargo +1.100.1 check --locked --offline -p db-pro-gpui -p db-pro-native`: PASS, exit 0. `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 build --release --locked --offline -p db-pro-gpui`: PASS, exit 0. Targeted nightly rustfmt check and `git diff --check`: PASS. Scoped `cc-scan` across six workbench files: 100/100, zero findings. No tests were run.
- SQLite metadata/runtime interaction in isolated `/tmp/db-pro-gpui-folder-runtime`: created folder `Reports`, selected it, saved `Post Split Runtime`, and observed the row as `Reports · Post Split Runtime`; selecting empty folder `Analytics` showed `No saved queries in ‘Analytics’.` No query execution was needed for this metadata-only workflow.
- Populated folder list, folder-create form, empty-folder filter and empty-name validation captures were inspected at 1280×800, 1440×900 and 1920×1080 in Light/Dark. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-query-folders-{populated,create,empty,create-error}-<size>-<theme>.png`. Create+save-to-folder round-trip capture: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-query-folders-saved-final-1280x800-light.png`.
- UX review using the repo UI rules and UI engineering/design-review skills: folder filters share a horizontally scrollable row to preserve result/editor space; creation stays inline; the selected folder is also named as the destination for new queries. Rename/delete row rendering was split into `query_rows.rs`, with command methods in `mutations.rs`; every focused submodule is at most 185 lines, while the shared workbench state remains 286 lines. No folder-delete control is exposed because the existing metadata stores query folder names without a foreign key or cleanup on folder deletion (`saved_query_repo.rs` blob `50de720dd14fa621664d4deef7217bab129a7bb2`, `schema.rs` blob `d8ff016cd6f77c39ad9ede9b3f32a6c9f1d830ca`).
- PostgreSQL is not verified; this feature only exercises local metadata, not a PostgreSQL connection. Stable loading-frame capture, keyboard-only/accessibility and desktop-compositor behavior remain unverified. Folder move/delete, tabs/session/schema, parameters and editor intelligence remain open; migration state stays `IMPLEMENTING`.

## GPUI saved-query folder move/delete increment (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe` (working tree has other user-owned Oracle/toolchain changes); source blob hashes: `query_workbench.rs` `ed499bd63bd5afa3bcce2abd215abbecfeb3c9e8`; `saved_queries.rs` `97713cf544fadf39b9b81d8d4f3f4e843c75ca54`; `saved_queries/folders.rs` `5dbda6e6a052193d8d591f9253356e11aaee86fe`; `saved_queries/folders/view.rs` `e0de256aaedc497b7aa7a8b66e0791d88e12ccc0`; `saved_queries/folders/view/delete.rs` `51fd4a28f904357382603f7f6c58555be270306b`; `saved_queries/mutations.rs` `c2e8e9cfc5b8713abdce187ce4de35b92f843d61`; `saved_queries/query_rows.rs` `53ca96568bc43443c6224ae895b87edde427ce0b`; `saved_queries/query_rows/moving.rs` `af9e68e1ee7847269656449cd30d172b73f5a1e1`; `saved_queries/query_rows/delete_confirmation.rs` `d3b21a429d18943c77be852f6e1eecf8d211a889`; `saved_query_repo.rs` `85542a98ba2bdd3805fd1acaa2c02fcf4f383720`; runtime worker `5a0691a302aa05ffff417e6a4f7e71f965d8128f`; query service `f589819f191e8b897a7cd6ce71b00823fc596159`.
- SQLite runtime interaction under `/tmp/db-pro-gpui-folder-runtime`: moved `Post Split Runtime` from `Reports` to `Analytics`, then to `Unfiled`; selected `Analytics` when empty, confirmed deletion, and observed the folder disappear while the query remained in All queries. Read-only metadata query showed only `Reports` and `Post Split Runtime` with empty `folder`.
- Repository deletion is one parameterized DELETE guarded by `NOT EXISTS`; zero affected rows returns `DbError::Conflict`. UI disables delete when saved queries still use the selected folder and asks for confirmation when it is empty. Query move uses the existing save command with the same saved-query ID, retaining name and SQL.
- Six release-binary screenshots of the populated query list with Move actions were inspected: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-query-folders-move-{1280x800,1440x900,1920x1080}-{light,dark}.png`. Their SHA-256 values in filename order: `1280-light` `cc2bfd51dae7c9802be7f3308c2868faa3a94a7c661ab838832ecafefdcfcbf3`; `1280-dark` `8f4c58738ee6124297f0c6420433fcf30fd6b6d79b952e0c9473001d3667c3ac`; `1440-light` `4c09db215227ec85908d385eda41735d9a86c4e9b332d446fada58cebc19e386`; `1440-dark` `6bf53a9d6b258edb4a4c48b9dcf608c64df15891979cadb7cadb5c353c544c6c`; `1920-light` `d5bfdc27c8bb385c1c7c5f3c05f727bc6f6e3cad763ce8429e273ccd2fbe3e68`; `1920-dark` `e74ac71437ee71449535f806371d46f15f51d88617ecced15439411232381c6f`.
- Interaction captures at 1280×800 Light: move options `gpui-kit-query-folders-move-options-1280x800-light.png` (`9993783b25eb9ea165078a14a1eea05397acd11c20b54ad8242eae015b9b6b3c`); moved query `gpui-kit-query-folders-moved-runtime-1280x800-light.png` (`a3456368efed9d8e9a318b9e5c694cd88d68e33888938086b143319461bc5e2e`); delete confirmation `gpui-kit-query-folders-delete-confirm-1280x800-light.png` (`97397571d4ff0e13381f2749666aa1f7532d3339b3160c790a279b4edaade18d`); post-delete query retained `gpui-kit-query-folders-deleted-1280x800-light.png` (`75c9e69473c4448b6c7b29395ba2dcfb8a5f4565f7a426197b967de07005dc70`). All are under `/home/vietis/.agents/outputs/db-pro/artifacts/`.
- Non-empty folder guard capture: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-query-folders-delete-blocked-1280x800-light.png` (`1b00e270e7c2ce1fae18706d736c141d1881992fbbebbe7d183d43bc0c2e2b56`) shows the disabled delete action and instruction to move queries out.
- UX review: Move appears on each query row and expands destination choices only for that row; Unfiled is offered only for filed queries, and the current folder is omitted as a no-op. Empty-folder delete is a compact inline action plus confirmation; a folder with queries says to move them out. Row move/delete confirmation and folder delete are separate modules; scoped `cc-scan` reports 100/100 with zero findings. Relevant files range from 56 to 164 lines; the shared workbench state remains 294 lines.
- Commands: `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 build --release --locked --offline -p db-pro-gpui` → exit 0; `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +1.100.1 check --locked --offline -p db-pro-gpui` → exit 0; `rustfmt --edition 2024 --check` on ten changed Rust source files → exit 0; scoped `python3 tools/cc-scan.py <ten changed Rust source files>` → 100/100, 0 errors/warnings; `git diff --check` → exit 0. `cargo +1.100.1 fmt --all -- --check` was unavailable because the pinned toolchain has no `cargo-fmt`; no tests were added or run.
- Limits: PostgreSQL behavior, keyboard-only/accessibility and desktop-compositor behavior remain unverified; no independent review. Migration remains `IMPLEMENTING`; query tabs/session/schema, parameters, completion/formatting, broader parity and eventual egui removal remain open.

## GPUI query parameters increment (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`; working tree also contains pre-existing Oracle/toolchain work. Current source blobs: `crates/core/src/domain/query.rs` `939f30ea2e3b9e82fc8ff633d74c5849bce6a64d`; `crates/core/src/domain/query/sql_parameters.rs` `644d706673e2ad0f0710c197db91a161c1b8ac67`; `crates/ui/src/query/sql_parameters.rs` `88fedd3cfc332cc63d5caddb3e96b07622edc2c5`; `crates/gpui-app/src/query_workbench.rs` `0c3ca6625503c5d23dfbd42c8256b8febf0e010f`; `crates/gpui-app/src/query_workbench/parameters.rs` `d347d88baf26491658ca3254a2aad5b8a33ac60e`; `crates/gpui-app/src/query_workbench/parameters_view.rs` `370c1355d35fe3a60e9542a3d0884b62614faf98`; `crates/gpui-app/src/query_workbench/view.rs` `6ece98a7442f844be95435a0352646e128c22486`.
- Parameter discovery/rewrite moved to framework-neutral `db-pro-core`; `db-pro-ui` retains its public import path as a compatibility shim. GPUI shows value fields only when SQL contains placeholders, binds values as `QueryParam::Text`, uses `RunQuery`, rejects scripts with more than one driver-split statement, and continues using `RunQueryMulti` otherwise. Oracle placeholders are emitted as `:1`, `:2`, …; this matches the `oracle-rs` positional-bind API, but Oracle runtime remains unverified.
- Runtime finding fixed in this increment: GPUI previously handled `QueryMultiCompleted` only, while bound `RunQuery` returns `QueryCompleted`; parameterized query state therefore stayed at Running. The single-query event now enters the same results/history path, with command results represented as affected rows when no result columns are returned.
- `cargo +1.100.1 check --locked -p db-pro-gpui -p db-pro-ui -p db-pro-app`: PASS, exit 0. `cargo +1.100.1 rustc --locked -p db-pro-gpui --bin db-pro-gpui -- -C link-arg=-L/tmp/db-pro-gpui-link`: PASS, exit 0. The plain `cargo +1.100.1 build --locked -p db-pro-gpui` could not link because the host lacks the unversioned `libxkbcommon-x11.so`; using a temporary `/tmp` symlink to the installed `.so.0` avoided a machine package change. `rustup run stable rustfmt --edition 2024 --check` on the six source files: PASS; `git diff --check`: PASS; scoped `python3 tools/cc-scan.py` on those files: 100/100, zero findings. No tests were added or run.
- SQLite manual runtime: cloned the saved `Local demo` connection metadata to an isolated temp data directory, opened the connection, ran `SELECT :value AS value;` with `42`, and observed `Completed in 0 ms`, query history incremented from 25 to 26, and `1 row(s)`. Capture: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-kit-parameters-result-1280x800-light.png`. A parameterized two-statement editor value was rejected with the explicit single-statement message. The parameter panel uses GPUI Kit `Input` and sits directly below the SQL editor; the editor contracts when bindings are present so the panel no longer overlaps it.
- UX review: labels remain the SQL placeholder names, the primary action changes from `Run script` to `Run query`, and values remain memory-only. The earlier parameter capture is superseded for layout evidence: Saved queries is now collapsed by default with its count and a reopen control, keeping the editor/results primary. A fresh SQLite `SELECT 1` shows its data row at 1280×800, 1440×900 and 1920×1080 Light, and at 1280×800 Dark. Empty workbench is captured at 1280×800 Light. Parameter-specific dark state, keyboard-only/accessibility, PostgreSQL and Oracle runtime, empty-string binding, and DML affected-row runtime remain pending. Loading/error states were not recaptured for this layout-only slice. PostgreSQL/Oracle parameter correctness remains an open P1 gate; lifecycle remains `IMPLEMENTING`.
- New layout captures: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-saved-queries-collapsed-1280x800-light.png`, `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-result-1280x800-light.png`, `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-result-1440x900-light.png`, `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-result-1920x1080-light.png`, `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-result-1280x800-dark.png`.

## GPUI PostgreSQL schema context + dependency refresh (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Source blobs: `query_workbench.rs` `6fee012de2aa5041ff38685fd4af519bf19a18a5`; `parameters.rs` `3b3e2881a76ac7b8aa20b384663e7beca1e95484`; `view.rs` `982eb2c8c112d81d7b42f4a3cad7c07c27460c42`; `schema.rs` `ec7898eae939d9b7f6b28975197a2001641b7521`; `schema_view.rs` `484c7263b1d4c7d8add5bb81e35532b56670d636`; `capabilities.rs` `ce75454566c570ebb4daf39be4f27d4a405bf757`; `postgres/search_path.rs` `5a4cdb0bcf10e8647ed1ca52ce8a9cb2759bbc9e`; `sqlite/introspect.rs` `ce50f23283e88529e415d5e28c1c03a2c4aecb95`; refreshed `Cargo.lock` `73d3640f6b4bef5816d1d825560e6bcd22d03131`.
- Schema UI: GPUI asks for `IntrospectSchema` only when the resolved driver is PostgreSQL and `DatabaseCapabilities::schema.schemas` is true. The searchable selector defaults to `public` when introspection contains it; clearing it leaves the database default. Both `RunQuery` and `RunQueryMulti` receive that selected value. SQLite has no named-schema capability, returns `main`, and does not receive an override. This is source evidence; PostgreSQL runtime behavior is not established here.
- Dependency freshness: crates.io search reports `gpui-kit 0.12.0`; `rustc +stable --version` is `1.100.1`. Official Rust release listing identifies `1.100.1` as the latest stable announcement on 2026-12-02. `cargo +1.100.1 update` refreshed the lockfile to latest compatible versions. `cargo update --dry-run --verbose` reports newer releases still constrained by existing direct/transitive version ranges; these major/API upgrades remain open in F7 rather than being reported as latest.
- Commands: `cargo +1.100.1 check --locked -p db-pro-gpui` PASS; `cargo +1.100.1 rustc --locked -p db-pro-gpui --bin db-pro-gpui -- -C link-arg=-L/tmp/db-pro-gpui-link` PASS; `CARGO_BUILD_JOBS=2 cargo +1.100.1 --config 'build.build-dir="/tmp/db-pro-gpui-workspace-check"' check --workspace --locked` PASS; `rustup run stable rustfmt --edition 2024 --check` on five changed Rust files PASS; scoped `python3 tools/cc-scan.py` PASS 100/100, zero findings. An initial default build-dir workspace check failed with ENOSPC; after `cargo clean --target-dir target-build` reclaimed 15.3 GiB of generated intermediates, the external `/tmp` build-dir workspace check passed. `git diff --check` PASS. No tests added or run.
- SQLite runtime: isolated saved connection opened in GPUI, `SELECT 1` completed with one result row and history refresh. Capture: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-schema-default-sqlite-1280x800-light.png`.
- Provider verification: local `pg_isready -h 127.0.0.1 -p 5432` returned no response; read-only Kiri container listing was empty. PostgreSQL custom-schema/search-path success/error and selector visual interaction remain pending. SQLite default-schema runtime passed. No Oracle schema behavior is claimed.
- Major-version freshness remains incomplete: the workspace check only proves the refreshed semver-compatible lock. Direct package/API upgrades listed under F7 still need separate compatibility slices. Lifecycle remains `IMPLEMENTING`.

## GPUI query editor execution shortcut (2026-12-02)

- Source blobs: `query_workbench.rs` `f4b36feb1c797396a26eb5ce8ceaeee31b289d5f`; `keyboard.rs` `56126028d41cc87fdce0e05a37100f00edcec1b7`; `view.rs` `cbfeff12579d46d3fefcf3af50a5d0ceecaf0f43`; GPUI Base input key map `75db9cb59ae1bb2e5998aa1bfd5d2cf320b49a63`; GPUI Kit input initialization/export `4cdeefdec5c9513b40889fd9fd3d44fb6c70441c`.
- UX decision: use the GPUI Kit Textarea's existing platform shortcut (`Ctrl+Enter` on Linux/Windows, `⌘+Enter` on macOS) and keep plain Enter for SQL newlines. Display the shortcut in the primary Run action so the feature is discoverable without adding a toolbar row or consuming editor/result space. The action continues through `QueryWorkbench::run`, preserving validation and destructive confirmation.
- Runtime: under Xvfb, focused the SQLite SQL Textarea and sent Ctrl+Enter; `SELECT 1` completed, query history incremented and one result row rendered. Inspected Light captures at 1280×800, 1440×900, 1920×1080 and Dark at 1280×800. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-run-shortcut-result-{1280x800-light,1440x900-light,1920x1080-light,1280x800-dark}.png`.
- Commands: `cargo +1.100.1 check --locked -p db-pro-gpui` PASS; plain build initially failed to link because host search path lacks unversioned `libxkbcommon-x11.so`; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +1.100.1 build --locked -p db-pro-gpui` PASS using an existing temporary symlink to installed `.so.0`; `rustup run stable rustfmt --edition 2024 --check` on three changed Rust files PASS; scoped `python3 tools/cc-scan.py` score 100/100, zero findings; `git diff --check` PASS. No tests added or run.
- Remaining: keyboard cancellation, query tabs/session, editor completion/formatting and keyboard-only/accessibility review are still open. Lifecycle remains `IMPLEMENTING`.

## GPUI query tabs and per-tab result state (2026-12-02)

- Source baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Current source blob IDs: `query_workbench.rs` `84a13d5c6f1f76a1897fe27725a3b01a90a0623e`; `tab_state.rs` `f47fbaedbacfd012644eaa3e422f5b868806a936`; `tabs.rs` `77be65ed96f09d4cce5b91b6df5623cacbbf39b2`; `tabs_view.rs` `aeff75c0758d77b3ec2f9842342392c2f191d4dc`; `keyboard.rs` `2e06270c4abfa62a5308356bbe6a1403aa63b5d7`; `parameters.rs` `ddd1488e050ae5a81d2fee42f5e72588ec081cee`; `parameters_view.rs` `500ccff229512efe0cd8572add945c32e8c2c3d3`; `schema_view.rs` `f786806fe4c882961e59cc8c0de2cdb26cc83123`; `history.rs` `84e92cf8f27cda313a8a31620d6f7f647d944307`; `saved_queries.rs` `d341d3482c8d9ea73bb3214e224b56fce64d003a`; `saved_queries/folders.rs` `a7762ea0b19b245eb9ec083d7ae608afca07cd0d`; `view.rs` `02895f4f2a9970586d8272e60dc09e673eb3173a`.
- UI decision: use the GPUI Kit folder `TabBar`, place it immediately above the SQL editor, and put `+ New query` in the bar suffix. This keeps tab ownership adjacent to its editor and avoids another toolbar row. Each tab owns its editor, schema selection, parameter inputs/values, running request, errors, confirmation and result table. Runtime capture later showed that a fixed 200 px hid the first result row at 1280×800; query editor height is now viewport-adaptive (100–200 px, 20 px shorter with parameters) to keep the SQL editor usable while exposing results sooner.
- Runtime: Xvfb with a copied metadata database containing only the sample SQLite connection. Opened query 1 (`SELECT 1`), created query 2 (`SELECT 22`), ran both, switched between them and observed query 2 restore its SQL and result; query history count increased. The original metadata database was not used for writes. This verifies the GPUI → runtime worker → SQLite → result event path for this slice; PostgreSQL/Oracle tab sessions are not claimed.
- Visual review: inspected normal query tabs/results in Light and Dark at 1280×800, 1440×900 and 1920×1080. At 1280×800, 260 px editor height clipped the first result row; reducing it to 200 px made the row visible. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-tabs-preserved-result-<size>-<theme>.png`.
- Commands: `cargo +stable check --locked -p db-pro-gpui` PASS; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui` PASS; scoped `python3 tools/cc-scan.py` on 12 query-workbench Rust files PASS, 100/100 and zero findings; `git diff --check` PASS; stable rustfmt check on the 12 query-workbench files PASS. No tests added or run.
- Limitations: tabs cannot yet be closed; the 50-tab cap therefore has no in-session recovery. Dirty-tab confirmation, transaction session IDs/close-session lifecycle, keyboard cancellation, completion/formatting, PostgreSQL/Oracle runtime, keyboard-only/accessibility and desktop-compositor behavior remain open. Migration remains `IMPLEMENTING`.

## GPUI per-tab provider session identity (2026-12-02)

- Source baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`; updated `query_workbench.rs` source blob: `84a13d5c6f1f76a1897fe27725a3b01a90a0623e`.
- The query dispatcher now copies the active `QueryTab.id` into `session_id` for both `RunQuery` and `RunQueryMulti`. Runtime's `with_query_session` task-local then gives PG/MySQL `SessionSlot` a non-empty, per-tab key instead of the shared empty key used by `None`.
- `cargo +stable check --locked -p db-pro-gpui` PASS; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui` PASS. Xvfb smoke on SQLite still executed `SELECT 22` and rendered one row; artifact: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-tabs-session-id-sqlite-1280x800-light.png`.
- This SQLite smoke does not prove PG/MySQL held-connection isolation. Their BEGIN/COMMIT/ROLLBACK paths and explicit session teardown remain pending; tabs still cannot be closed.

## GPUI query-tab close and transaction guard (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Current source blobs: `query_workbench.rs` `2b5f72310174e9c1f2f787edd010722d14ea0c01`; `tab_state.rs` `75503c97969d63631d1a5f9a771cea1fb1cf92a6`; `tabs.rs` `9176bfde0cacaaf6e802e5cb6bf9b77c177f96d8`; `tabs_view.rs` `84e1ebffefbd33b6a742daf889faa51052748bf8`; `history.rs` `82b7891d165ed7fec018a94318a311021bb11357`; `saved_queries.rs` `0d23b8dba88fbaf35e5ea5f351b1fbada770c2a1`; `view.rs` `eb60b56338050cce160059ad8b5f7a3c348e62b1`.
- Closing the active tab refuses while its query is running or its transaction is open/pending. Edited SQL shows an explicit discard confirmation; closing the final tab creates a fresh blank tab. Loading SQL from history/saved queries resets the clean baseline. Successful Save query records its exact submitted SQL as the baseline, so subsequent edits remain dirty.
- Transaction-control dispatch is recognized per driver-split statement through `db_pro_core::domain::transaction_control::transaction_control`; pending state records statement indexes and settles each control from the corresponding result. A successful BEGIN opens that tab's transaction state; COMMIT/ROLLBACK clear it. Running another tab is blocked while another tab holds an open or pending transaction. Each query request retains its tab ID as the provider `session_id`.
- `cargo +stable check --locked -p db-pro-gpui`: PASS. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`: PASS. Targeted stable rustfmt check: PASS. Scoped `python3 tools/cc-scan.py` on seven query-workbench files: 100/100, zero findings. `git diff --check`: PASS. No tests added or run.
- Manual SQLite/Xvfb UI interaction opened a dirty-close confirmation and kept the SQL visible behind it. Light and Dark captures were visually inspected at 1280×800, 1440×900 and 1920×1080: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-tab-close/dirty-close-confirm-<size>-<theme>.png`.
- Confirmed `Discard and close` on the sole tab replaces it with a blank `Query 1`; capture: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-tab-close/discard-last-tab-1280x800-light.png`.
- Limits: PostgreSQL/MySQL/Oracle transaction behavior, begin/commit/rollback runtime, and provider-session teardown are not verified. Closing is blocked for a tab with an open transaction because there is no close-session command. Keyboard-only/accessibility and desktop compositor behavior are not covered. Migration remains `IMPLEMENTING`.

## GPUI focused-editor keyboard cancellation (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Current source blobs: `query_workbench.rs` `2b5f72310174e9c1f2f787edd010722d14ea0c01`; `keyboard.rs` `2e06270c4abfa62a5308356bbe6a1403aa63b5d7`; `view.rs` `eb13d17164d50d805b4a35f3a34faab0b6387722`.
- The SQL editor surface listens for bubbling Escape and cancels only if the active tab still has a running request. The Textarea handles Escape first, so its completion/selection/popup behavior remains intact. The running action is labeled `Cancel · Esc`.
- SQLite/Xvfb runtime used a recursive query with a large limit; Ctrl+Enter started it, Escape cancelled it, status changed to `Query cancelled`, and history incremented. Capture: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-tab-close/escape-cancel-1280x800-light.png`. Running-state captures were visually inspected at all required sizes/themes: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-tab-close/query-running-cancel-<size>-<theme>.png`.
- `cargo +stable check --locked -p db-pro-gpui`: PASS. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`: PASS. Targeted stable rustfmt check: PASS. Scoped `python3 tools/cc-scan.py` on eight query-workbench files: 100/100, zero findings. `git diff --check`: PASS. No tests added or run.
- Limits: only SQLite runtime was exercised. PostgreSQL cancellation behavior, keyboard-only/accessibility and desktop compositor behavior remain unverified. Migration remains `IMPLEMENTING`.

## GPUI query SQL formatting (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Current source blob IDs: `crates/core/src/domain/query.rs` `4e783639d06954acd6c393325d4ab86ba598925f`; `crates/core/src/domain/query/sql_format.rs` `33743526a7223e4476bcd7883868156e2308bd78`; `crates/ui/src/query/sql_format.rs` `21938ac03ae355220802b5f2749bbd7fbc3a341b`; `crates/gpui-app/src/query_workbench.rs` `86aaabea4a829a59e64657a32cb2b6c4b37f22f2`; `crates/gpui-app/src/query_workbench/view.rs` `4b14a1c9af5fab8be3d0fd0f44d7e3f073235527`; `crates/gpui-app/src/query_workbench/formatting.rs` `8e99c381ea8ea0572fb09226ba8c1ccb6e6fa4f4`.
- The formatter's quote/comment-aware scanner now lives in `db-pro-core`; the existing `db-pro-ui` formatter delegates to the same function. GPUI exposes `Format SQL` beside Run, formats a selected range or the full SQL, restores selection/caret and records the change in undo history. The action is disabled during execution.
- SQLite/Xvfb interaction: formatted `select id,label from demo where id=1 order by id` into clause-separated SQL; Ctrl+Z restored the exact original SQL; Ctrl+Enter then returned the single expected row. Six normal result captures were visually inspected: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-sql-format/format-result-{1280x800,1440x900,1920x1080}-{light,dark}.png`.
- `cargo +stable check --locked -p db-pro-ui`: PASS. `cargo +stable check --locked -p db-pro-gpui`: PASS. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`: PASS. Targeted stable rustfmt: PASS. Scoped `python3 tools/cc-scan.py` on five formatter/editor files: PASS 100/100, zero findings. `git diff --check`: PASS. `cargo +stable fmt --all -- --check`: failed on formatting diffs in unrelated workspace files; the changed files above pass targeted rustfmt. No tests added or run.
- Limits: SQLite only; PostgreSQL/MySQL/Oracle formatting and editor completion remain pending. The formatter deliberately handles common clause boundaries conservatively and is not a full SQL pretty-printer. Migration remains `IMPLEMENTING`.


## GPUI query editor component migration (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Current source blobs: `tab_state.rs` `9885a0370cf75ab60280966304569d2d39ea1a34`; `keyboard.rs` `fca04865095dbfe2a33d74f8caee91aa0bcbcc25`; `view.rs` `662e6a5ec0dc4d7a45c735de430b7ee7182ca228`.
- Replaced GPUI Kit `Textarea`/`TextareaState` with `Editor`/`EditorState` for the SQL surface and added the accessible name `SQL query editor`. Kept state and key handling in the existing small query-workbench modules. The code editor exposes the line gutter and the Kit completion integration point; no SQL completion provider is claimed.
- SQLite/Xvfb runtime retained SQL formatting, Ctrl+Z undo, Ctrl+Enter execution and Escape cancellation after the component switch. The query returned the expected `alpha` row; cancellation showed `Query cancelled`. Light/Dark result captures were inspected at 1280×800, 1440×900 and 1920×1080 under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-editor-component/editor-result-<size>-<theme>.png`; cancel capture: `editor-cancel-1280x800-light.png`.
- `cargo +stable check --locked -p db-pro-gpui`: PASS. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`: PASS. Targeted stable rustfmt check: PASS. Scoped clean-code scan on the three changed query-workbench files: 100/100, zero findings. `git diff --check`: PASS. No tests added or run.
- UX review: line numbers make multi-line SQL easier to track; at 1280×800 the editor and first result row remain visible. PostgreSQL/MySQL/Oracle behavior, keyboard-only accessibility and actual SQL completion remain unverified. Migration remains `IMPLEMENTING`.


## GPUI shell modularization (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Current source blobs: `main.rs` `21393f02b49cb3e7ec2a90fe88d033a2334c9985`; `app.rs` `1b32ab9d0844354e40bf56e0c5cc66c2ea9ad4b3`; `app/connection_editor_view.rs` `f291805109ef024103b221b1ddf8016a113935df`; `app/connection_fields.rs` `d68a23c052fbb3f6700037e3937a96716683dcc7`; `app/connection_list_view.rs` `3a8fd229e05d19177644a4c83668b42249e630b8`; `app/query_view.rs` `4bac6a294881dcc32472fa87a7fdde6e342d0486`.
- `main.rs` is now a seven-line entry point. `app.rs` owns runtime/shell state, `app/` modules own the connection form/list and query shell views, and `connection_fields.rs` owns shared field visibility/rendering/validation. The form's data engine, remote transport, authentication, feedback and footer paths are separate helpers. Runtime command and UI behavior were preserved.
- Xvfb release-binary captures for the connection editor and empty connections list were inspected in Light/Dark at 1280×800, 1440×900 and 1920×1080. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-shell-modularization/{connection-editor,connections}-<size>-<theme>.png`.
- `cargo +stable check --locked -p db-pro-gpui`: PASS. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`: PASS. Targeted stable rustfmt: PASS. Scoped clean-code scan on six files: 100/100, zero findings. `git diff --check`: PASS. No tests added or run.
- UX review: connection actions remain pinned while long forms scroll; list empty state and actions remain visible without clipping at all three sizes. Only visual/runtime startup was checked; form submit/edit and provider runtime were not exercised. Overall migration remains `IMPLEMENTING`.

## Lát nâng SQLx/rusqlite (2026-12-02)

- `cargo +stable check --locked -p db-pro-infrastructure`: PASS sau khi nâng SQLx 0.9.1, rusqlite 0.43.0 và ipnetwork 0.21.
- `cargo +stable check --locked --workspace`: PASS, exit 0 trên stable Rust 1.100.1 sau khi cập nhật rustls 0.23.47.
- `cargo +stable tree --locked -p db-pro-infrastructure -i libsqlite3-sys`: chỉ có `libsqlite3-sys 0.40.0` qua rusqlite 0.43.0; `sqlx-sqlite` không được kích hoạt.
- SQLx dynamic SQL compile fix được đặt tại connector; lớp `QueryService` đã xác thực safety policy trước khi gọi, còn dữ liệu tiếp tục đi qua bind arguments. SQLite rusqlite iterator và mutable progress-handler API đã được cập nhật.
- `rustup run nightly rustfmt ... --check` trên sáu file Rust liên quan và `git diff --check`: PASS. Clean-code `--diff --ratchet --ci`: 0 errors; 7 cảnh báo heuristic/nợ kích thước còn hiển thị trong phạm vi diff workspace rộng.
- `cargo test` không chạy. Không có PostgreSQL, SQLite hay Oracle runtime được mở trong lát này; compile không thay thế provider verification.
- `cargo +stable update --dry-run --verbose` vẫn liệt kê major upgrades bị manifest giới hạn; xem F7. Lát dependency chưa hoàn tất toàn bộ yêu cầu latest package.

## GPUI SQL completion (2026-12-02)

- Replaced the pending `EditorState` completion hook with a `CompletionProvider` on each query tab. It returns context-aware catalog items from `UiSchemaSummary` plus SQL keywords, suppresses suggestions inside quoted strings/comments, and uses GPUI Kit's built-in caret menu. Ctrl/⌘+Space is the discoverable manual trigger; arrow keys and Enter accept the selected item.
- Runtime evidence: connected only to an isolated SQLite database at `/tmp/db-pro-gpui-completion-runtime.sqlite`, containing `customers(id, display_name, created_at)`. The completion menu showed those columns and their types after `SELECT `; `FROM ` showed the table and `main` schema. Arrow-down + Enter replaced the prefix with `display_name`.
- Six release-binary screenshots were visually inspected at 1280×800, 1440×900 and 1920×1080 in Light and Dark: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-sql-completion/completion-{1280x800,1440x900,1920x1080}-{light,dark}.png`. Details were shortened to `table · type` after the first visual review showed truncation in the compact menu.
- `cargo +stable check --locked -p db-pro-gpui`: PASS. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`: PASS. Targeted nightly rustfmt for the three completion modules and `git diff --check`: PASS. Scoped clean-code scan: 96/100, 0 errors, 4 warnings (completion function just over the line/complexity budgets and two catalog helpers with five parameters).
- `cargo +nightly fmt --all -- --check` and `cargo +nightly fmt -p db-pro-gpui -- --check` report formatting differences across other files in the existing broad migration diff; the new completion modules pass direct rustfmt check. No tests were added or run.
- PostgreSQL/MySQL/Oracle completion runtime, automatic-trigger behavior, keyboard-only accessibility and full SQL alias/CTE-aware completion remain unverified. Overall migration remains `IMPLEMENTING`.

## sqlparser latest release compatibility (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact working-tree source blobs: `crates/app/Cargo.toml` `4023eb4ed9f2ae8e38af8ad9457b3b4fd0c1a8a4`; `crates/ui/Cargo.toml` `61238932e48eff8fac73a536e50711a3e2829651`; `crates/ui/src/query/visual_builder.rs` `034302bf95db689e0a549d47133216815648b29f`; `crates/ui/src/query/schema_completion.rs` `fa0e597eb13da9afb03cea061447a34bdd43c9fa`; `Cargo.lock` `765a37ae93525b7c98595c80241ad8a329382f93`.
- Raised both direct dependency constraints from `sqlparser = "0.52"` to `"0.64"` and updated the lockfile to 0.64.0. Updated visual-builder AST conversion for new `OrderByKind`, `OrderByOptions`, `LimitClause`, `ObjectNamePart`, and `ExprWithAliases`; unsupported constructs return explicit errors where the visual model cannot preserve semantics.
- `cargo +stable check --locked --workspace`: PASS, exit 0. `cargo +stable build --release --locked -p db-pro-native`: PASS, exit 0. `rustfmt --edition 2024 --check crates/ui/src/query/visual_builder.rs`: PASS. Checking both changed Rust files reports unrelated formatting differences elsewhere in `schema_completion.rs` and `tests/schema_completion_tests.rs`; those lines were left untouched. `git diff --check` on the changed files: PASS.
- No tests were run. This is compile/build evidence only; parser round-trip behavior and PostgreSQL/SQLite runtime behavior have not been exercised. Dependency modernization remains open for the package list in F7; overall GPUI migration remains `IMPLEMENTING`.

## Persisted query cancellation status (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs: `crates/core/src/application/query_service.rs` `c735efdb1e576374ff9e3097bdc57b6fb5d7a119`; `crates/core/src/domain/history.rs` `b195ccc3a25925685b7893cc00c0a85fa0374cb0`; `crates/core/src/ports/query_history_repository.rs` `cc006b4698fd91b9c7bfa74f01e3e6a68483094d`; `crates/core/src/ports/mod.rs` `6f1050cbde626aa5d44c3aa3c51249748848625e`; `crates/infrastructure/src/meta/migration.rs` `11314f03fbd1b5442d5c5f2c49e1f16937a529f9`; `crates/infrastructure/src/meta/query_history_repo.rs` `4ee44fd940f90aa334d71115ab4001d99b16a423`; `crates/infrastructure/src/meta/schema.rs` `4308ed28471506ec2a0e53d02b1b28e2efcd96e1`; `crates/ui-adapter/src/translate/translate_map.rs` `87bb706040c1bd132da2616a983d776fcedddc0c`.
- `QueryHistoryStatus` and the `NewQueryHistory` persistence record carry `Success`, `Failed` or `Cancelled` through `QueryService`, the SQLite metadata repository and UI adapter. Schema migration v5 adds `status`, maps legacy `success = 0` rows to `failed`, and keeps the existing `success` column. Transaction cancellation remains typed if its result code changes to `TRANSACTION_FINAL_OUTCOME_UNKNOWN`.
- `cargo +stable check --locked --workspace --all-targets --message-format short`: PASS, exit 0; this compiled test targets but did not execute tests. `cargo +stable clippy --locked --workspace --all-targets -- -D warnings`: PASS, exit 0. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-native -p db-pro-gpui`: PASS, exit 0. Targeted Rust 2021 rustfmt, `git diff --check` and scoped `cc-scan` (100/100): PASS.
- The all-target compile also exposed and this working tree fixes migration compatibility issues: SQLx 0.9 dynamic fixture SQL uses `AssertSqlSafe` after checking generated/quoted identifiers; moved native test imports, rusqlite mutable actor calls and a moved `HashMap` import were corrected. No tests or PostgreSQL/SQLite/Oracle runtime checks were run. Migration and provider behavior remain pending; overall GPUI migration remains `IMPLEMENTING`.

## GPUI searchable table browser (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs: `crates/gpui-app/src/query_workbench/schema.rs` `051dd44f57c11c3c4ba824710b716e545745cfd1`; `crates/gpui-app/src/query_workbench/schema_view.rs` `4a87175a106a884594f68efb06e7f28f02956439`; `crates/gpui-app/src/query_workbench/view.rs` `4cc656dd1f4e81ccdab622af66fdaf405b0b25f1`.
- Added a searchable picker backed by the existing connection schema summary; selection shows column names, types, primary-key and nullability metadata. No SQL is generated and no database mutation is issued by this browser.
- `cargo +stable check --locked -p db-pro-gpui`: PASS. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`: PASS. `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS. Targeted stable rustfmt, scoped `python3 tools/cc-scan.py` (100/100, zero findings), and staged/unstaged `git diff --check`: PASS. No tests were added or run.
- At the compile handoff, runtime/UI evidence had not yet been collected. Runtime follow-ups below supersede that checkpoint for SQLite; PostgreSQL and Oracle table browsing remain unverified. Keep the migration `IMPLEMENTING`.
- Runtime follow-up: launched the release binary on Xvfb with an isolated `DB_PRO_DATA_DIR` and a read-only SQLite fixture. Runtime logs show connection completed and schema introspection completed with `tables=2`; the searchable picker listed `main.customers` and `main.invoices`, and selecting `main.customers` rendered `id`, `display_name`, `email`, and `created_at` with the expected types, primary-key and nullability labels.
- Visually inspected populated state in Light and Dark at 1280×800, 1440×900 and 1920×1080. Captures: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-browser/` (`<size>-<theme>-populated.png`). No tests were run.
- Runtime follow-up for empty/error: a valid empty read-only SQLite file produced `tables=0` and the UI message `No tables found on this connection.`; a deliberately invalid SQLite file connected, then schema introspection surfaced `query failed: file is not a database`. Both states were visually inspected in Light and Dark at all three sizes; captures use `<size>-<theme>-empty.png` and `<size>-<theme>-error.png` in the same artifact directory. SQLite's populated/empty/error matrix is verified; PostgreSQL and loading-state evidence remain pending.

## GPUI table data preview (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact working-tree source blobs: `crates/gpui-app/src/query_workbench.rs` `757fd0d06649dfb435c2eabcc486f65bf04e3b5f`; `view.rs` `cfc58b88902071ea335c45d712587390904d90ed`; `schema_view.rs` `d9ec82cbc3d83cc2768c55ae70a6a4b9271a635a`; `table_data_preview.rs` `5409ee7f4ada61df3a8ccde48f658d6796503f5f`; `table_data_preview_view.rs` `73dd0409c372ae0af0f44a291d2c1f8f9a4c5072`; `table_data_table.rs` `bf757d6ce6d3e19992b253890bc20b114f808fa0`.
- Reused `UiCommand::LoadTableData` with a 50-row page size, backend total count, and no generated SQL or mutations. The preview has separate loading, error and empty presentations, and Back to query returns to the existing tab/editor state. Query loading or open/pending transactions block entering the preview.
- Runtime evidence: isolated SQLite fixture returned rows 1–50/60, then 51–60/60; Back to query preserved `SELECT 1;`. A zero-row table showed `This table has no rows.`; dropping a table after schema introspection showed `Load failed` and the database error. Screenshots were inspected in Light and Dark at 1280×800; populated state was also inspected in Light and Dark at 1440×900. Light captures include the last page and query return. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-browser/table-data-preview/`.
- Validation: `cargo +stable check --locked -p db-pro-gpui`, `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`, `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`, targeted stable rustfmt and scoped `python3 tools/cc-scan.py` all pass. No tests were added or run.
- Loading state did not remain visible long enough in the SQLite runtime to capture; it remains code/build checked only. PostgreSQL and Oracle table-data preview runtime remain pending. GPUI under Xvfb did not create a window at 1920×1080 in this environment (X11 reported no XInput pointer and Mesa lacked DRI3); this size/theme capture remains pending.

## GPUI table preview text filter (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs: `crates/gpui-app/src/query_workbench.rs` `872e4011f0ac3a2ff567d7f91815ae3fceeef023`; `query_workbench/table_data_filter.rs` `ab6eed3a3756d24b4d744b85909112281522313e`; `query_workbench/table_data_filter_view.rs` `e77f7d425bc59dc6a3491e95f4838874d7d34b22`; `query_workbench/table_data_preview.rs` `b2e8fa33448d18f3c346ad8f0dd9c21caeb72254`; `query_workbench/schema_view.rs` `9be4e82c1585b20603bbc9a33ed4841dd0da6ed2`; `query_workbench/table_data_preview_view.rs` `01787e1e0d7156cac9c3d7af095aabc02803a3fb`.
- `cargo +stable check --locked -p db-pro-gpui`: PASS. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`: PASS. `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS. Targeted stable rustfmt and scoped `python3 tools/cc-scan.py` (100/100, zero findings): PASS. No tests were added or run.
- `cargo +stable fmt --all -- --check`: FAIL on formatting diffs across unrelated existing workspace files; the six source files in this slice pass targeted `rustfmt +stable --edition 2024 --config skip_children=true --check`.
- Runtime: isolated SQLite demo at 1280×800 Light showed the default 1–50/60 rows, `display_name contains 5` returned 1–15/15, and Clear restored 1–50/60. Captures are in `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-browser/table-filter/`.
- PostgreSQL/Oracle runtime, loading capture, Dark mode and 1440×900/1920×1080 filter captures remain pending. Xvfb launched at 1280×800 despite XInput/DRI3 warnings; this does not provide evidence for larger sizes or other providers.

## GPUI table preview server-side sorting (2026-12-02)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs: `crates/gpui-app/src/query_workbench/table_data_preview.rs` `79581a17253c0f36f6e4a7ed5af1e59f93bcdae0`; `table_data_preview_view.rs` `22d1762202c89c91d5e60841fb3d39c00419f509`; `table_data_table.rs` `8f830ac31858ae220a694583f6bc0c3c69eef03f`.
- `cargo +stable check --locked -p db-pro-gpui`: PASS. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`: PASS. `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS. Targeted `rustfmt +stable --edition 2024 --config skip_children=true --check` and scoped `python3 tools/cc-scan.py` (100/100, zero findings): PASS. No tests were added or run.
- SQLite runtime: clicking the `id` sort header produced 60→11 (descending first page), then 1→50 (ascending first page), and the third click cleared sort; filtered and paged reads continue through the same `LoadTableData` command. Six inspected captures cover Light/Dark at 1280×800, 1440×900 and 1920×1080: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-browser/table-sort/`.
- Sorting over PostgreSQL/Oracle remains unverified. This UI slice adds no per-frame sort or full-result allocation: sorting is requested on header interaction and the database returns at most the existing 50-row page. The repository perf scan was not run; its registered grid benchmarks cover the egui result grid, not this GPUI preview.

## GPUI table preview staged typed editing (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs: `query_workbench.rs` `cc99ea1bda66850f8ea2cdf04168e9ad35e9fcd0`; `table_data_edit.rs` `0b9a575314ec818a1713a129aff17d9f9d1a2ccd`; `table_data_edit/identity.rs` `2f7b2873f0445b8a5f7601ff760fddaea570edbf`; `table_data_edit/values.rs` `8b6baa41551bd5bbe6dfca5da60984121a3643bf`; `table_data_edit_actions.rs` `b0c6e2f16253410c848dae10259184205fef8879`; `table_data_edit_view.rs` `ef779ba2db38542edb29067ba6069f2ecca07b5a`; `table_data_preview.rs` `cb2ddd2899088fdb65646717d535b42bbf3efd6e`; `table_data_preview_view.rs` `d987f7ebae1c9655c7935ff0f049c63481b54529`.
- Source behavior: staged values retain original PK values/types; supported editing includes text, bool, integer, decimal/float, UUID, JSON, and date/time/timestamp values. Primary/generated/identity cells, missing key metadata, read-only connections, invalid/unknown/binary types, NULL on NOT NULL columns, and truncated cells are blocked. `Set NULL` is distinct from text entry. Apply uses `UiCommand::ApplyTableChanges`; success reloads rows; rolled-back failures retain staged edits; unknown outcomes hide the overlay and lock discard until rows reload. Anchors at these blob hashes: `table_data_edit.rs:31,167`; `table_data_edit/identity.rs` `editable_column`/`row_key`; `table_data_edit/values.rs:32,54,145,170,200,227`; `table_data_edit_actions.rs:12,71,95`; `table_data_preview.rs:201,242,259`; `table_data_edit_view.rs:19,76`; `table_data_preview_view.rs:26`.
- Targeted `rustfmt +stable --edition 2021 --config skip_children=true --check` on the eight changed Rust files: PASS. `cargo +stable check --locked -p db-pro-gpui`: PASS. `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS. Scoped `python3 tools/cc-scan.py ... --fail-on error`: PASS, 100/100, zero findings. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS. `git diff --check`: PASS. Direct dependencies reuse versions already locked in the workspace; `Cargo.lock` was refreshed for the package dependency list. No tests were added or run.
- Runtime attempt: a writable scratch SQLite fixture and separate `DB_PRO_DATA_DIR` were created under `/tmp/db-pro-gpui-edit-validation`. Xvfb attempts started the release process but `xwininfo -root -tree` showed no application window. An earlier black root capture was discarded. No UI interaction or database mutation is claimed.
- Provider matrix: SQLite — runtime pending; PostgreSQL — runtime pending; Oracle — capability and runtime pending. Do not infer provider support from the generic command protocol or this source slice.
- UI review: separate typed editor plus visible staged count and explicit Apply/Discard keeps the grid stable and makes the pending-write step visible. Binary/bytes editing remains pending. Runtime visual review in Light/Dark at 1280×800, 1440×900 and 1920×1080, including loading/error/empty states, remains pending.

## Rust and dependency freshness checkpoint (2026-12-03)

- Current stable Rust was verified as `1.100.1` (released 2026-11-27) from the [official Rust release list](https://blog.rust-lang.org/releases/) and [Rust 1.100.0 announcement](https://blog.rust-lang.org/2026/11/12/Rust-1.100.0/); the 1.100.1 patch is reflected in the release list.
- `cargo +stable update --dry-run --verbose` completed without changing the lockfile and identified `pin-project-lite` 0.2.19 as a compatible patch, plus newer versions constrained by current manifest/transitive ranges. `cargo +stable update -p pin-project-lite --precise 0.2.19` updated the lockfile from 0.2.17 to 0.2.19.
- `cargo +stable update -p generic-array --precise 0.14.9` failed as expected from dependency constraints: `crypto-common` 0.1.7 requires `generic-array = 0.14.7` exactly via `digest` 0.10.7 and `sha2` 0.10.9. No forced override was applied. The crypto cohort upgrade is still pending.
- `cargo +stable check --locked -p db-pro-gpui`: PASS; `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS. Tests were not run. The initial check hit ENOSPC; deleting regenerable `target-build/` intermediates freed space, after which all three commands passed.
- Runtime remains pending: the release binary did not create an X window under Xvfb (`xwininfo -root -tree` showed no app window), so no UI or DB mutation was verified in this checkpoint.

## Crypto dependency refresh (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact working-tree blobs: `Cargo.toml` `0c66a52f558371479bdcf815f9de7c0853ef79da`; `Cargo.lock` `0faf1c2600cea3967fee8165c65168dc89fc1b9d`; `crates/infrastructure/src/secret/encryption.rs` `a50e5b7fab86ae53eadfd87277059f99996726b8`.
- `cargo +stable info aes-gcm@0.11.1`, `argon2@0.6.0`, and `sha2@0.11.3` confirmed the selected latest releases and Rust minimum versions below 1.100.1. Workspace declarations and lockfile were advanced to those versions. SHA-256 and Argon2 caller semantics remain the same; AES-GCM nonce/key handling now uses non-deprecated fallible APIs.
- `cargo +stable check --workspace --locked`: PASS after API fixes. `cargo +stable clippy --workspace --locked -- -D warnings`: PASS. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS. `rustfmt +stable --edition 2021 --check crates/infrastructure/src/secret/encryption.rs`: PASS. Scoped `python3 tools/cc-scan.py crates/infrastructure/src/secret/encryption.rs --fail-on error`: 100/100, zero findings. `git diff --check`: PASS. No tests were run.
- `cargo +stable update -p generic-array --precise 0.14.9`: BLOCKED by `crypto-common` 0.1.7 exact requirement `=0.14.7`, currently reached via `oracle-rs` 0.1.7 → `aes` 0.8.4 → `cipher` 0.4.4. `cargo tree --locked -i generic-array@0.14.7 --workspace` also shows SQLx MySQL and GPUI `oo7` consumers. No lockfile change resulted from the failed precise update.
- `cargo tree` confirms `sha2` 0.11.3 is used directly by DB Pro code; 0.10.9 remains transitively for `oracle-rs`/`oo7`. Provider behavior, encryption runtime round-trip, and tests were not run in this dependency compatibility slice.

## Reqwest dependency refresh (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact working-tree blobs: `Cargo.toml` `d5bdd727c6a42249d3872cc24016145898a12588`; `Cargo.lock` `c789c51c247004bda8cf52fd2d4fccdd1b7df6c4`.
- `cargo +stable info reqwest@0.13.5` confirmed release 0.13.5 and MSRV 1.85, below pinned Rust 1.100.1. `cargo +stable update -p reqwest --precise 0.13.5` updated the lockfile. The only Rust call site uses `Client::builder().timeout(...).build()` and required no API change.
- Enabled `json` and the new `rustls` feature with default features disabled. The old `rustls-tls` feature in reqwest 0.12 mapped to WebPKI roots; reqwest 0.13 `rustls` enables `rustls-platform-verifier`, so the trust source now follows the platform verifier/native certificate store. TLS verification remains enabled, but the trust-root behavior changed and no live provider request was made.
- `cargo +stable check --workspace --locked`: PASS; `cargo +stable clippy --workspace --locked -- -D warnings`: PASS; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS. No tests were run.

## GPUI binary-cell editing (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact working-tree source blobs: `table_data_edit.rs` `9c4a6f160343e6d167a5f5392285f46a6515d55d`; `table_data_edit/values.rs` `0937135f0d0d3fee699df3629ea4a622cdd6a199`; `table_data_edit_view.rs` `dcb8d0d69dca619d9dcb9adf7a37395be0f15596`.
- The GPUI table editor now chooses GPUI Kit `Textarea` for binary column types and retains `Input` for existing scalar edits. Hex parsing accepts optional `\\x` or `0x` prefixes and whitespace; rejects odd-length/non-hex input; caps decoded input at 32,768 bytes; returns `UiCell::Bytes` in the existing protocol format. Blank hex encodes empty bytes, while `Set NULL` remains separate. Truncated cells remain blocked by the existing safety check. Source anchors at these blobs: `table_data_edit.rs:31,69,80,131,153`; `values.rs:29,54,264`; `table_data_edit_view.rs:57,107`.
- UX review: use multiline input for larger hex values, state the accepted notation and cap, and explain blank versus NULL. Keep staged count plus explicit Apply/Discard so users review writes before mutation. No new theme colors or raw egui controls were introduced.
- `cargo +stable check --locked -p db-pro-gpui`: PASS; `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS; targeted stable rustfmt: PASS; scoped `python3 tools/cc-scan.py ... --fail-on error`: 100/100, zero findings; `git diff --check`: PASS. Tests were not run.
- Runtime boundary: this slice has no fresh UI or database runtime evidence. Earlier Xvfb attempts showed no GPUI window, and binary edit has not been exercised on SQLite, PostgreSQL or Oracle. Light/Dark captures at 1280×800, 1440×900 and 1920×1080 remain pending.

## GPUI schema relationship preview (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact working-tree source blobs: `query_workbench.rs` `e74b3bf0b87276f673d3394758edfdefa2f107dd`; `schema_view.rs` `a388565458726c693d2cb8daa36ac3c278dfc394`; `schema_relations_view.rs` `5bc224b2d8c7814ea750d539ba68906a2fd77b5b`.
- The selected table's schema preview now displays each foreign key as source columns → target schema/table (target columns), with no block when none exist and a 72 px bounded scroll area for long lists. Source anchors at those blobs: `schema_view.rs:82-119`; `schema_relations_view.rs:7-40`.
- UX review: keep relationships contextual to the selected table and below the existing compact column list; avoid expanding the always-visible query header. The focused implementation lives in its own 41-line module.
- `cargo +stable check --locked -p db-pro-gpui`: PASS (exit 0); `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS (exit 0); `rustfmt --edition 2021` on the three changed Rust files: PASS (exit 0); `python3 tools/cc-scan.py ... --fail-on error`: 100/100, zero findings; `git diff --check` on source files: PASS. No tests or release build were run for this slice.
- Runtime boundary: no UI/database runtime evidence collected. SQLite/PostgreSQL relationship mappings and required Light/Dark captures remain pending; Oracle schema capability remains disabled in the current preset.

## GPUI schema overview directory (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact working-tree source blobs: `query_workbench.rs` `4a806a5c1597b9ef9ba4e3e074a268c525082a03`; `view.rs` `acbcda04572a609f63c43e11eef40ba7c44524c0`; `schema_view.rs` `8764a8b41b5720a18062584600da90724189782a`; `schema_overview_view.rs` `81ad7cde1ad093b54eccd7e43dce9c19a726b17f`; `schema_overview_view/table_card.rs` `46980b91f25fe63a247cbd526a81360b1fe8bbb2`.
- Added a separate overview screen showing table/view counts and virtualized 72 px table rows with column/relationship/row counts. Each row's View rows action calls the existing preview path. Empty schema state is explicit. Source anchors: `schema_overview_view.rs:13-42`; `schema_overview_view/table_card.rs:10-58` at the exact blobs above.
- UX review: keep all-table discovery out of the query header, virtualize rows to avoid mounting every table card at once, and leave detailed columns/foreign-key mappings in the selected-table view. Uses GPUI Kit `Button`/`Label`/`VirtualList` and existing theme tokens; no egui widgets.
- `cargo +stable check --locked -p db-pro-gpui`: PASS (exit 0); `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS (exit 0); `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS (exit 0); targeted stable rustfmt: PASS; scoped clean-code scan: 100/100, zero findings. No tests run.
- Runtime boundary: overview was not opened against a database and no screenshots were captured. SQLite/PostgreSQL and required Light/Dark size matrix remain pending. This is a table directory slice, not ER canvas parity.

## GPUI ER neighborhood map (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs: `query_workbench.rs` `adc8dd42edfe4e09ea67f1a59dfc064936596c6a`; `view.rs` `e2db749e13f0797523ae856a6dcb67cce756deb6`; `schema_overview_view/table_card.rs` `5f40778b82e3f16fc367cec7832684defb7512ac`; `schema_diagram_view.rs` `0f181838174d5a845c5d20a7d1ee63cde43fc6be`; `schema_diagram_view/layout.rs` `e94c32988c63beda7e30fd82f4a9366b727d767c`; `schema_diagram_view/edges.rs` `edb2a1bc589306b9a497c0862e9ba06f5b80e46e`; `schema_diagram_view/table_node.rs` `7884e0b7128e265e2a7b1e433e574ae2725aa7c8`; `schema_diagram_view/relations.rs` `516f87ac7cc264fa14c10b3c9916b03c2e908db9`.
- Table-directory action sets the focused table (`table_card.rs:61-66`); workbench routes to the diagram (`view.rs:287-288`). Layout takes direct FK neighbors, caps four neighbor tables and six links, records omitted counts, de-duplicates neighbors and positions self-references separately (`layout.rs:37-59,72-124,127-156`; edge path `edges.rs:34-64`). Node cards show up to five columns and use the existing guarded table preview (`table_node.rs:12-82`); visible FK mappings are also listed as text (`relations.rs:8-49`). These anchors refer to the exact blobs above.
- UX review: enter the neighborhood from the row being explored, preserve the query editor behind the view, show FK direction and mappings, keep the focused node visually distinct, and disclose omitted nodes/links. Use GPUI's re-exported Canvas primitive only for connector strokes; controls, labels and node cards use GPUI Kit components/theme tokens. Scroll handles the bounded fixed layout.
- Neighbor collection de-duplicates in expected O(1) using `HashSet` while retaining source discovery order; visible node and edge counts remain capped. This removes the prior repeated linear `Vec::contains` check.
- Dependency checkpoint: `cargo +stable info gpui-kit` reports `0.12.0`; `cargo +stable update --dry-run --verbose` reports zero compatible lockfile changes. It lists newer major egui/eframe releases and other constrained packages; their upgrade/removal remains in separate dependency/cutover slices. No dependency was added or changed here.
- `cargo +stable check --locked -p db-pro-gpui`: PASS (exit 0); `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS (exit 0); `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS (exit 0); targeted stable rustfmt check: PASS; scoped clean-code scan: 100/100, zero findings. ER perf-audit command ran and returned WARN because its documented native painter timing requires runtime measurement; no tests run.
- Runtime boundary: graph was not opened against SQLite or PostgreSQL and no screenshots were captured. Required Light/Dark size matrix remains pending. Pan/zoom, drag, persisted layout, broad graph search and runtime layout evidence are not implemented by this slice.

## GPUI ER zoom controls (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs: `query_workbench.rs` `b5fa117c6e4af8ab5f38b60612572a9d47f9e0bd`; `schema_overview_view/table_card.rs` `0f98f02d794aeef0971fb49b7920758e5d138f3d`; `schema_diagram_view.rs` `38169ded24253e203b216a1d2d4442f5e4535a4d`; `schema_diagram_view/edges.rs` `f300a15875daad0e3d74c57f7a6a9ba4e847ec60`; `schema_diagram_view/table_node.rs` `b2d8dac0664aae87926ecfa5d5bee1d1b8bf2c45`; `schema_diagram_view/zoom.rs` `ba2c2a347aee4ce0e02a594e5f1f57af4a23d525`.
- The diagram header provides accessible zoom out/in controls and a percentage button that resets to 100% (`schema_diagram_view.rs:56-132`). Canvas accepts trackpad pinch and Ctrl/Cmd+wheel while unmodified scroll remains navigation (`schema_diagram_view.rs:134-165`; `zoom.rs:1-14`). Opening another table resets zoom (`table_card.rs:61-68`). Node text/dimensions/positions and connector positions/strokes scale together (`table_node.rs:12-84`; `edges.rs:16-106`).
- UX review: put scale controls beside the selected table title, show the active percentage, reset predictably when opening another table, and preserve ordinary scroll navigation. No palette or typography changes were introduced; existing GPUI Kit controls and theme tokens remain in use.
- `cargo +stable check --locked -p db-pro-gpui`: PASS (exit 0); `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS (exit 0); `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS (exit 0); targeted stable rustfmt check: PASS; scoped clean-code scan: 100/100, zero findings. No tests run.
- Runtime boundary: no GPUI window interaction or screenshot was collected for these controls. The PostgreSQL/SQLite ER runtime matrix and Light/Dark 1280×800, 1440×900, 1920×1080 visual matrix remain pending. Drag-to-pan, draggable nodes, saved layout and large-schema search/selection remain incomplete.

## GPUI ER drag-to-pan (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs: `query_workbench.rs` `3fc537eb7fd8ea45d26650c3c883e735b75a78c3`; `schema_overview_view/table_card.rs` `f725a916357c8e61a4dd1328fcea70c853c0d97a`; `schema_diagram_view.rs` `45c0a3c34ed7c7545e060364ce2bb466f5238d4a`; `schema_diagram_view/pan.rs` `24c9a38a3dcfc056d1db36022f689444563218bd`; `schema_diagram_view/edges.rs` `c3f896fb1bd44d384d063739d21a0e324a7906c5`; `schema_diagram_view/table_node.rs` `f1e788ce5ffeda2bf48fc9300eaff8857d2eced4`.
- `DiagramPan` stores the bounded offset and pointer anchor separately (`pan.rs:1-38`). The canvas starts pan on middle-button down, updates while held, and ends outside the canvas; left-button actions are untouched (`schema_diagram_view.rs:160-178`). Nodes and FK strokes use the same offset, and canvas extent grows when panned right/down (`schema_diagram_view.rs:179-186`, `edges.rs:16-36,70-108`, `table_node.rs:12-84`). Directory selection resets pan (`table_card.rs:61-69`).
- UX review: preserve primary-click actions for row preview; use middle-drag as an alternate to ordinary scroll/scrollbar navigation; bound movement to 360 px per axis; explain middle-drag in the reset control tooltip.
- `cargo +stable check --locked -p db-pro-gpui`: PASS (exit 0); `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS (exit 0); `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS (exit 0); targeted stable rustfmt check: PASS; scoped clean-code scan: 100/100, zero findings. No tests run.
- Runtime boundary: no pointer interaction or screenshot was collected. The SQLite/PostgreSQL ER matrix, Light/Dark 1280×800, 1440×900, 1920×1080 visuals, node dragging, saved layout and large-schema search/selection remain open.

## GPUI ER node dragging (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs: `query_workbench.rs` `6551220fd65b5dcb3f280ea41f28a96b1e1a7916`; `schema_overview_view/table_card.rs` `ba08db79afd67106e3de5c5fde4f60137b18903a`; `schema_diagram_view.rs` `064a466d53d511b49a31428ec8c1e22c90aebbe1`; `schema_diagram_view/table_node.rs` `a301c4f08d2af6874eecfa982bb27f2ab01f0c7d`; `schema_diagram_view/node_drag.rs` `e02f9ad3614825dda8991a0bf7037073a21485a9`; `schema_diagram_view/edges.rs` `c3f896fb1bd44d384d063739d21a0e324a7906c5`.
- Node position overrides are scoped by focus table and node identity and restored before edge geometry is rendered (`node_drag.rs:18-39`; `schema_diagram_view.rs:32-54`). Left-drag starts only over the table-name area; the canvas tracks movement and ends the gesture on mouse release (`table_node.rs:70-102`; `schema_diagram_view.rs:180-200`). Coordinates are bounded to the fixed layout; `edges.rs` reads node positions from the same layout.
- UX review: use the title as the drag target; keep `View rows` outside that target; preserve the canvas pan/zoom gestures. Layout is session-only, not persisted across reopen.
- `cargo +stable check --locked -p db-pro-gpui`: PASS (exit 0); `cargo +stable clippy --locked -p db-pro-gpui -- -D warnings`: PASS (exit 0); `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS (exit 0); targeted stable rustfmt check: PASS; scoped clean-code scan: 100/100, zero findings. No tests run.
- Runtime boundary: no pointer gesture or screenshots were collected. SQLite/PostgreSQL ER behavior, Light/Dark 1280×800, 1440×900, 1920×1080 visuals, layout persistence and large-schema search/selection remain open.

## GPUI ER layout persistence (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact source blobs: `migration.rs` `d201903a3c50a271fb5e91849120186a10b8ead5`; `store.rs` `42df4a4c676f1be75ef65b43c6d517274e8558f2`; `runtime_protocol.rs` `d578169602333054001482dddc8ef7013c939827`; `schema_diagram_layout_api.rs` `dbcaf337dd484502432bb58505d363b80ec199b1`; `schema_diagram_layout_worker.rs` `9264b69f41ad5cf7bdb3017c6d444303c04b2b88`; `worker.rs` `2566dcbb190b386958401bc093909ba74bf12393`; `runtime/lib.rs` `d8fae8070b39208e1d871f7569afcaf77dd11ada`; adapter `schema_diagram_layout.rs` `79a7edd272ab0f8c05f0abca6828cb4c425211cb`; adapter `translate_cmd.rs` `1324d935de36724239def4dede590e48bb6c2232`; adapter `translate_evt.rs` `daf46cbe611eb39e779f3b70fbda547cfe025b1d`; workbench `query_workbench.rs` `2005c394dcb18775eb82a1308dee9a9a2b3eaf3c`; diagram view `schema_diagram_view.rs` `fe8aa76084b975409bf6c02683957b41882da685`; node state `node_drag.rs` `dcebf8d171028512562f4e3224687cdfc0c81f6b`; persistence `persistence.rs` `b69c6781c228db315affacebd6ddda5c1dda5d0b`; drag target `table_node.rs` `dd092e657535725139e97ec9db4fe853ccac726e`; entry point `table_card.rs` `d136cc3f3e64eaeb9062bbc20c1013c741b63efb`.
- Migration v6 creates `schema_diagram_layouts`, keyed by connection/schema/focused table (`migration.rs:22-62`). The metadata repository uses parameterized reads/upserts (`store.rs:33-78`); runtime validates the connection UUID and decoded position names/finite coordinates (`schema_diagram_layout_api.rs:12-75`).
- The UI loads when a focused diagram opens, keys restored positions by focus and node identity, clamps coordinates, cancels an outstanding load when drag begins, saves on drag end, and displays loading/saving/error status (`persistence.rs:6-118`, `node_drag.rs:18-104`, `schema_diagram_view.rs:25-110`, `table_node.rs:70-103`). Runtime protocol/adapter routing is split into their own modules; the large worker and translator files only dispatch to those modules.
- UX review: keep each connection/schema/focus layout independent, show asynchronous status inline with the diagram, and avoid an in-flight restore moving a node after a user starts dragging. No theme or palette changes.
- `cargo +stable check --locked -p db-pro-infrastructure -p db-pro-runtime -p db-pro-ui-adapter -p db-pro-gpui`: PASS, exit 0. `cargo +stable clippy --locked -p db-pro-infrastructure -p db-pro-runtime -p db-pro-ui-adapter -p db-pro-gpui --all-targets -- -D warnings`: PASS, exit 0. `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`: PASS, exit 0. Targeted nightly rustfmt check, clean-code diff-ratchet and `git diff --check`: PASS. No tests run.
- Gate limits: `cargo +stable fmt --all -- --check` reports broad formatting differences in the already modified workspace; targeted formatting for this slice passes. Repo-wide raw `tools/cc-scan.py . --fail-on error` reports legacy findings; the project diff-ratchet reports 0 failures. No GPUI pointer/runtime round-trip or screenshots were collected. SQLite metadata migration, reopen persistence, PostgreSQL diagram flow and the required Light/Dark × 1280×800/1440×900/1920×1080 visual matrix remain pending.

## GPUI schema directory search (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`. Exact working-tree source blobs: `query_workbench.rs` `47e9d603a81f26019e16d068766127990637b9ed`; `schema_overview_view.rs` `0f370d6378f36fd6ee40171d7254d181d7470a9b`; `schema_overview_view/table_search.rs` `b35b3dfa1d2431c42b96a77e65c5ed510d610ff9`.
- Search filters schema and table names case-insensitively, reports visible/total counts, leaves the result rows virtualized, and provides Clear and no-match states. Search input/rendering is in a separate 41-line module; it uses GPUI Kit `Input`/`Button` and the existing overview composition (`schema_overview_view.rs:16-44`; `table_search.rs:10-40`).
- UX review: keep discovery in the schema directory rather than adding noise to the query header; retain the virtual list after filtering; let the matching row remain the direct Diagram/View rows selection point. This adds a focused module instead of growing the already broad workbench renderer.
- Runtime evidence: SQLite fixture with four tables; entering `invoice` showed `2 of 4` rows (`main.invoice`, `main.invoice_line`) in Light mode at 1280×800. Screenshot: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-schema-search/schema-search-invoice.png`.
- `cargo +stable check --locked -p db-pro-gpui`, matching Clippy `--all-targets -- -D warnings`, locked release build, targeted nightly rustfmt, clean-code diff-ratchet and `git diff --check`: PASS from the source-change checkpoint. No tests run. No dependency changed in this slice.
- Runtime limits: only a four-table fixture was used; genuinely large-schema filtering/selection is pending. The subsequent no-match/Clear/diagram captures were black because the app window exited during the interaction attempt and are not evidence. Dark mode, 1440×900/1920×1080, loading/error/empty states, ER persistence reopen and PostgreSQL diagram behavior remain pending.
- Compatibility: the old egui app persists a connection-wide `ErLayoutSnapshot` under `dbpro.native.er-layouts-v1` (`crates/ui/src/diagram/persistence.rs` blob `afad3908f06dc4d51f226d84431040db07fe66c6`, `crates/app/src/app/app_storage.rs` blob `19588416ea4a4499ec5ec837bd97fdc2836ee0e7`). GPUI uses a separate per-focus metadata table and does not import that format; migration/compatibility must be handled before final UI cutover.

## Rust/dependency freshness and legacy event routing (2026-12-03)

- Current toolchain: `rustc +stable --version` → `1.100.1 (20ddd0171 2026-11-25)`. `cargo +stable info gpui-kit` → `0.12.0`; the GPUI Kit release page also identifies `0.12.0` as its latest release. The Rust release list identifies `1.100.1` as latest stable on this date.
- Before update, `cargo +stable update --dry-run --verbose` identified `anstyle 1.0.14 → 1.0.15` as an available compatible lock update. Applied it. At that checkpoint the dry-run listed 13 package families still behind their latest releases; subsequent sections track later upgrades. No forced crypto dependency override was made.
- Exact working-tree blobs: `Cargo.lock` `c4f580255fbebc97ecaf7e60453767a68de3dae7`; `crates/app/src/runtime/event_router.rs` `dd5655b4f38a3ef1541205f7267be3688b66fcc3`.
- The first workspace check after adding GPUI ER layout events failed because the legacy egui `DbProApp::apply_runtime_event` match omitted `SchemaDiagramLayoutLoaded` and `SchemaDiagramLayoutSaved`. Added an explicit no-op branch with a comment: these events are owned by the GPUI workbench, matching the existing intentional GPUI-only event handling in this router.
- `cargo +stable check --workspace --locked`: PASS. `cargo +stable clippy --workspace --all-targets -- -D warnings`: PASS. `rustfmt +nightly --edition 2021 --check crates/app/src/runtime/event_router.rs`: PASS. `python3 tools/cc-scan.py crates/app/src/runtime/event_router.rs --fail-on error`: 100/100, zero findings. `git diff --check`: PASS. No tests run.
- Scope limit: the 13 major/outdated package families, including egui/eframe slated for removal, still need explicit upgrade/removal decisions and compatibility builds; this checkpoint does not claim the whole dependency graph is latest.

## Criterion 0.8 refresh and crypto pin audit (2026-12-03)

- `cargo +stable info criterion` reports latest `0.8.2`. Updated the workspace dependency from `0.5` to `0.8.2`; Cargo moved `criterion`/`criterion-plot` to `0.8.2`, `itertools` to `0.13.0`, added `alloca`/`page_size`, and removed `is-terminal`.
- Criterion 0.8 deprecates its own `black_box`; both benchmark files now import `std::hint::black_box`. This keeps benchmark behavior while removing all deprecation warnings from the all-target build.
- Exact working-tree blobs: `Cargo.toml` `a702278b81b565f225dcca1972681c39c8b1a461`; `Cargo.lock` `ff3b836d6ba999416ee9f962818151284a2db6a0`; `crates/app/benches/result_grid_benchmarks.rs` `fcce0bb446eb8facac70ad5045209ccf43d49376`; `crates/infrastructure/benches/sqlite_benchmarks.rs` `57190a3dea8785e5abd50363e26728db0b18acf1`.
- `cargo +stable check --workspace --all-targets --locked`: PASS after warning fix. `cargo +stable clippy --workspace --all-targets --locked -- -D warnings`: PASS. Targeted nightly rustfmt and `git diff --check`: PASS. No tests or benchmark runs performed.
- Current `cargo +stable update --dry-run --verbose`: 0 compatible lock updates and 12 dependency families with newer releases listed. Major release work/removal remains open; the earlier status counted 13 before Criterion was upgraded.
- Crypto decision: keep `generic-array 0.14.7` as required by `crypto-common 0.1.7`. RustCrypto pinned it to work around #2036; `generic-array` 0.14.8 introduced a deprecation warning on the 0.x API that broke downstream `-D warnings` builds. Revisit with the `aead 0.6` / `hybrid-array` cohort; do not patch the upstream pin without resolving its compatibility reason. Sources: [upstream pin PR](https://github.com/RustCrypto/traits/pull/2088), [generic-array issue #158](https://github.com/fizyk20/generic-array/issues/158).

## Rand 0.10 refresh (2026-12-03)

- Updated the workspace's direct `rand` requirement from 0.8 to 0.10.4. Oracle's current `oracle-rs 0.1.7` still brings transitive `rand 0.8.8`; it remains a separate upstream-constrained dependency.
- Updated nonce generation in `crates/infrastructure/src/secret/encryption.rs` for Rand 0.10: use `rand::rngs::SysRng` and return a `DbError::EncryptionFailed` if the OS random source fails. This preserves cryptographic OS randomness and makes the failure explicit rather than silently substituting a weaker source.
- Exact working-tree blobs: `Cargo.toml` `6e5cf71c2421a58b0389da45e7f6e162456fa3ee`; `Cargo.lock` `008c6a8415d4b67f8e8de0969f6a813ea41e2949`; `crates/infrastructure/src/secret/encryption.rs` `37c24047bbd9abbb4a0f51edeeeeafcd5ed237f1`.
- `cargo +stable check --workspace --all-targets --locked`: PASS. `cargo +stable clippy --workspace --all-targets --locked -- -D warnings`: PASS. `cargo update --dry-run --verbose`: 0 compatible lock updates; 11 direct dependency families still show newer releases. No tests run.
- Provider/dependency limit: `rand 0.8.8` remains underneath Oracle's `oracle-rs 0.1.7`; do not force a second incompatible Rand major into that crate without updating or patching the Oracle driver cohort deliberately.

## Mockall 0.15 refresh (2026-12-03)

- `cargo +stable info mockall` reports current latest `0.15.0` (MSRV 1.77). Updated workspace requirement from `0.13` to `0.15.0`; lockfile updates `mockall` and `mockall_derive` together to `0.15.0`.
- Existing use is limited to `#[cfg_attr(test, mockall::automock)]` port traits and `mockall::predicate::eq`; all test targets compile with the new release.
- Exact working-tree blobs: `Cargo.toml` `ef0d3e2922dd207c63178d0e889be1e27f0dc9de`; `Cargo.lock` `72343247013a838adeb1c7fce9bb452f6f36587c`.
- `cargo +stable check --workspace --all-targets --locked`: PASS. `cargo +stable clippy --workspace --all-targets --locked -- -D warnings`: PASS. `cargo +stable update --dry-run --verbose`: 0 compatible updates; 10 package families still have newer releases. Tests were compiled but not executed.

## Oracle query schema selector (2026-12-03)

- Baseline HEAD: `72a3ab4c4015afa20518e836f07054a1faf71efe`; working tree contains other migration changes. Source blobs: Oracle connector `crates/infrastructure/src/oracle/connector.rs` `7228195e3d8c7cedbf3607856050c548d131ddef`; query module `crates/infrastructure/src/oracle/query.rs` `3bd010d9e1698ec55591b1f59caf246affa9837d`; schema module `crates/infrastructure/src/oracle/schema.rs` `0d60796992fbb2322247ec75a62bc34adf7443c4`; session module `crates/infrastructure/src/oracle/schema_session.rs` `2a4bf4c6f4e380231acc037256efa23d9e704468`; Oracle module `crates/infrastructure/src/oracle/mod.rs` `5d3166321ecd1fa5d8b0f56f523c0448a9c9ba23`; capability preset `crates/core/src/domain/capabilities/capability_presets.rs` `b848acc40eed077c54a74ca0310af1438b0984fc`; GPUI selector `crates/gpui-app/src/query_workbench/schema.rs` `8c0ae7502092a700cc08591cff9d3681056016b1`; runtime order preservation `crates/runtime/src/api.rs` `e1e90dd90ab1fcf6cd6d08f929d9c6d7c6eac29f` and `crates/ui-adapter/src/translate/translate_evt.rs` `daf46cbe611eb39e779f3b70fbda547cfe025b1d`; legacy fallbacks `crates/app/src/connection/connection_status.rs` `569aa0ad598c0474c21999fdb5e5b00e8dcd53d2`, `crates/app/src/query_workbench/query_session.rs` `2afb313085e47cb1d4fea86f7b7dd6188f871dde`, `crates/app/src/query_workbench/query_view.rs` `4e44b81eb2ee3943828c7df2f6b6b2cc917a341f`, `crates/app/src/query_workbench/query_context_picker_view.rs` `31aea5e31a26fc45d147c1f48584741c8a24eef6`.
- Provider behavior: Oracle lists current schema plus owners visible through `ALL_TABLES`, switches schema with quoted `ALTER SESSION SET CURRENT_SCHEMA` around each selected-schema query, and restores the captured connection default after completion or query error. `CURRENT_SCHEMA` does not grant privileges: [Oracle 19c ALTER SESSION](https://docs.oracle.com/en/database/oracle/oracle-database/19/sqlrf/ALTER-SESSION.html). PostgreSQL query schema selection is unchanged and supported. SQLite has no schema selector and stays capability-gated.
- UX evidence: observed selector reuses the GPUI Kit searchable `Select` and the existing “Query schema” accessibility label; existing schema loading/error and connection-default states remain. Legacy query picker shows the connection-default hint before Oracle introspection completes. No Oracle runtime screenshot was collected.
- `cargo +stable check --locked -p db-pro-core -p db-pro-infrastructure -p db-pro-gpui -p db-pro-app`: PASS (exit 0).
- `cargo +stable clippy --locked -p db-pro-core -p db-pro-infrastructure -p db-pro-gpui -p db-pro-app --all-targets -- -D warnings`: PASS (exit 0).
- `rustfmt +stable --edition 2024 --config skip_children=true --check` on the eleven changed Rust source files: PASS. `git diff --check`: PASS. `python3 tools/cc-scan.py <10 changed source paths> --fail-on error`: PASS (98/100; two existing long-function warnings). Tests were not run; Oracle query selection, privilege-denied behavior, restore-on-timeout, and Light/Dark captures at 1280×800, 1440×900 and 1920×1080 remain runtime gates.

## Tiberius 0.13.0 dependency refresh (2026-12-03)

- Upstream release page lists Tiberius 0.13.0 as latest; `cargo +stable info tiberius@0.13.0` reports Rust 1.88 MSRV. Stable toolchain: `rustc +stable --version` → `1.100.1 (20ddd0171 2026-11-25)`.
- Updated workspace requirement from 0.12 to exact 0.13.0. Lock update removed Tiberius' old rustls 0.21 / bigdecimal 0.3 cohort and uses rustls 0.23 / bigdecimal 0.4 already present in the workspace. Tiberius 0.13 defaults to 15s handshake and 30s per-round-trip command deadlines; `sql_server_config` explicitly disables those defaults because the connector already wraps login at 10s and manages query timeout by killing/reconnecting the session.
- `cargo +stable update -p tiberius --precise 0.13.0`: PASS (exit 0).
- `cargo +stable check --locked --all-targets -p db-pro-infrastructure`: PASS (exit 0).
- `cargo +stable clippy --locked --all-targets -p db-pro-infrastructure -- -D warnings`: PASS (exit 0).
- `rustfmt +stable --edition 2024 --config skip_children=true --check crates/infrastructure/src/sqlserver/connector.rs`, `git diff --check`, and `git diff --cached --check`: PASS. No tests or SQL Server runtime checks run.
- `cargo +stable update --dry-run --verbose`: 0 compatible lock updates; 9 other direct package families still list newer versions. SQL Server runtime behavior after the driver change remains pending.

## rust_xlsxwriter 0.105.0 dependency refresh (2026-12-03)

- `cargo +stable info rust_xlsxwriter@0.105.0` reports 0.105.0, Rust 1.88 MSRV; workspace stable is Rust 1.100.1. Upstream changelog lists 0.105.0 dated 2026-11-29 as current and documents breaking changes in 0.99–0.101; existing call sites use standard worksheets and do not match `XlsxError` variants.
- Updated the workspace requirement from 0.80 to 0.105 and lockfile from 0.80.0 to 0.105.0; `zip` moves from 2.6.1 to 9.9.0 with its required graph changes. No Rust source compatibility patch was necessary.
- `cargo +stable update -p rust_xlsxwriter --precise 0.105.0`: PASS (exit 0).
- `cargo +stable check --locked --all-targets -p db-pro-core -p db-pro-app -p db-pro-ui`: PASS (exit 0).
- `cargo +stable clippy --locked --all-targets -p db-pro-core -p db-pro-app -p db-pro-ui -- -D warnings`: PASS (exit 0).
- `cargo +stable tree -p db-pro-core -i rust_xlsxwriter`: resolves to 0.105.0. `cargo +stable update --dry-run --verbose`: 0 lock updates; 8 direct dependency families remain constrained by manifests/graph. `git diff --check` and `git diff --cached --check`: PASS. Tests and generated Excel runtime checks were not run.
- Source blobs: `Cargo.toml` `a65dfe9b3b36a169a399e0e6f1bb336febbaabb0`; `Cargo.lock` `ed8881ab03d5d86b1a6ec737e8e286a66e89c959`.
- Limit: compile/clippy confirm API compatibility; opening generated workbooks in spreadsheet software was not runtime-verified. Overall GPUI migration stays IMPLEMENTING and dependency freshness remains open for the eight constrained families.

## rust-i18n 4.2.4 dependency refresh (2026-12-03)

- Upstream release page marks 4.2.4 as latest (2026-09-29); `cargo +stable info rust-i18n@4.2.4` reports version 4.2.4. Workspace stable is Rust 1.100.1. The v4.0 migration guide records Rust 1.80 as its MSRV after replacing `once_cell` with `std::sync::LazyLock`.
- The workspace previously used 3.1.5 while GPUI Kit already depended on 4.2.4. Updated the direct range to 4.2 and removed the duplicate 3.1.5 macro/support crates and old `serde_yaml` dependency from the lockfile.
- Existing DB Pro call sites use `t!`, `locale()` and `set_locale()`; no custom `Backend`, `SimpleBackend` or removed `once_cell` API is used. No Rust source compatibility patch was necessary.
- `cargo +stable update -p rust-i18n@3.1.5 --precise 4.2.4`: PASS (exit 0); the version-qualified package is required because both 3.1.5 and 4.2.4 were present in the pre-update graph.
- `cargo +stable check --locked --all-targets -p db-pro-ui -p db-pro-app -p db-pro-native -p db-pro-gpui`: PASS (exit 0).
- `cargo +stable clippy --locked --all-targets -p db-pro-ui -p db-pro-app -p db-pro-native -p db-pro-gpui -- -D warnings`: PASS (exit 0).
- `cargo +stable update --dry-run --verbose`: 0 lock updates; 7 dependency families remain behind current releases. `cargo +stable tree -i rust-i18n@4.2.4` shows the direct DB Pro crates and GPUI Kit sharing one version. Diff checks passed. Tests and locale runtime/screenshot checks were not run.
- Source blobs: `Cargo.toml` `b780e7e1df577e51425c452d40f5c6f1f9e617f6`; `Cargo.lock` `9c2eed910ee3a1cd87ee017015c7887216e538fe`.
- Limit: compile/clippy verify macro/API compatibility, not translated text quality or runtime locale switching. Overall migration remains IMPLEMENTING; dependency freshness is still open for the seven constrained families.

## GPUI connection workspaces (2026-12-03)

- Change: keep one `QueryWorkbench` per open connection, show open connections in a GPUI Kit tab bar, return to Connections without dropping query state, and reselect an already-open connection instead of reconnecting. Split workspace state, tab rendering, and runtime event handling into focused modules; `app.rs` is 386 lines and the new event handler module is 176 lines. Hide host/port for SQLite entries so the list no longer displays the meaningless `:0` endpoint.
- Runtime: isolated app metadata and two scratch SQLite files; opened both connections, ran `select 42 as workspace;` in Local A, opened Local B, returned to Local A and confirmed both SQL and the result row remained. Logs show one connection start per ID; reopening A did not start a duplicate connection. No user connection data was used.
- Visual review: normal workspace shown at 1280×800, 1440×900 and 1920×1080 in Light and Dark. Captures are under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-workspaces/` (`workspace-state-retained-1280x800-light.png` plus `workspace-open-<size>-<theme>.png`). The two-tab interaction is visible in `workspace-state-retained-1280x800-light.png`; other viewport captures confirm workspace layout and theme scaling.
- Verification: `cargo +stable check --locked --all-targets -p db-pro-gpui` PASS; matching all-target Clippy with `-D warnings` PASS; `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +stable build --locked -p db-pro-gpui` PASS; scoped clean-code scan on 9 files PASS, 100/100 with zero findings; `git diff --check` PASS. No tests were added or run.
- UI assessment: connection tabs sit directly above the query editor, where users can relate each SQL/result workspace to its connection; a continuously available Connections action supports returning to the list. Existing GPUI Kit components and theme tokens are reused. Screenshots cover normal workspace only; loading/error/empty-state visuals and native compositor/accessibility behavior remain pending.
- Limitations: workspace state is session-only; there is no tab close/disconnect action. Runtime provider proof is SQLite only. Migration lifecycle remains IMPLEMENTING.

## GPUI connection workspace close and disconnect (2026-12-03)

- Change: add a Close connection action on the connection tab bar, call the existing `UiCommand::Disconnect`, remove a workspace only after the `connection.disconnected` completion event, and keep it when the runtime reports failure. Confirm before discarding dirty SQL or in-progress/staged table edits; block close while SQL runs, a transaction is open/pending, destructive-query confirmation is unresolved, schema/table requests run, table mutation outcome is unknown, or schema layout persistence is in flight.
- Runtime: isolated two-connection SQLite fixture. Clean close returned to Connections; reopening the saved connection started a second provider connection. Changed SQL displayed an inline confirmation; Keep workspace retained the SQL; Disconnect and discard returned to Connections only after confirmation. Running `BEGIN;` then Close showed the commit/rollback guard and left the workspace open. Captures: `workspace-close-result-1280x800-light.png`, `workspace-close-confirmation-1280x800-light.png`, `workspace-close-kept-1280x800-light.png`, `workspace-close-discarded-1280x800-light.png`, `workspace-close-transaction-blocked-1280x800-light.png`, and `workspace-reconnected-1280x800-light.png` under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-workspaces/`.
- Visual review: normal workbench and close action inspected in Light/Dark at 1280×800, 1440×900 and 1920×1080 (`workspace-close-layout-<size>-<theme>.png`). The confirmation banner and transaction guard were inspected at 1280×800 Light. Loading/error/empty-state matrix and native compositor/accessibility review are still pending.
- Verification: `cargo +stable check --locked --all-targets -p db-pro-gpui` PASS; matching Clippy with `-D warnings` PASS; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked -p db-pro-gpui` PASS; scoped clean-code scan on 11 files PASS, 100/100, zero findings; targeted rustfmt and staged/unstaged `git diff --check` PASS. No tests were added or run.
- Provider matrix: SQLite close, guard and reconnect runtime PASS. PostgreSQL and Oracle close/session teardown remain NOT VERIFIED.
- Limitation: SQL and editor state are session-only; closing the app still does not restore workspaces. Migration remains IMPLEMENTING.
## GPUI table-cell edit runtime regression — 2026-12-03

- Baseline HEAD: `54a6705131e90b311411f010f832becee91b15f7`; source blob `crates/gpui-app/src/query_workbench/table_data_preview.rs` `730311bf87166e61212287b73ce1771531aa0450`.
- The earlier Xvfb attempts recorded below did fail to create a window. A later deterministic Xvfb run succeeded; those earlier statements describe their own attempts and do not represent the current runtime status.
- Reproduction: on a scratch SQLite database, open Schema overview → View rows → select a table cell. Before the fix, this panicked with `cannot update db_pro_gpui::query_workbench::QueryWorkbench while it is already being updated`.
- Root cause/fix: the `TableState` selection and double-click subscribers synchronously updated the parent workbench during its own update. Both now defer that parent update with `cx.defer(...)` until the current effect cycle ends.
- Runtime: selection and editor opened without panic. Staging then Apply changed `(1, 'Alpha')` to `(1, 'alpha applied')`; staging then Discard kept that applied value. For rollback, two staged rows were prepared and the second row was deleted externally before Apply; the conflicting mutation failed with `table mutation affected no rows`, and the first staged row remained unchanged. The external deletion was part of the isolated conflict fixture.
- Visual review: editor fit checked in Light/Dark at 1280×800, 1440×900, and 1920×1080. Screenshots: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-workspaces/table-edit-cell-selected-1280x800-light.png`, `table-edit-cell-editor-1280x800-light.png`, `table-edit-staged-1280x800-light.png`, `table-edit-applied-1280x800-light.png`, `table-edit-discarded-1280x800-light.png`, `table-edit-rollback-1280x800-light.png`, and `table-edit-verified-editor-{1280x800-dark,1440x900-light,1440x900-dark,1920x1080-light,1920x1080-dark}.png`.
- Verification: `cargo +stable check --locked --all-targets -p db-pro-gpui`, `cargo +stable clippy --locked --all-targets -p db-pro-gpui -- -D warnings`, `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked -p db-pro-gpui`, targeted rustfmt, diff checks, and scoped clean-code scan passed (100/100, zero findings). No tests were added or run.
- Limits: SQLite only; PostgreSQL/Oracle runtime, binary-cell edits, unknown-outcome recovery, loading/empty visual states, and native compositor/accessibility review remain open. The placeholder-row concern was investigated and fixed later in the GPUI Kit table filler-row section below.

## GPUI binary-cell editor runtime and uppercase type fix — 2026-12-03

- This runtime pass supersedes the binary-edit pending statement in the earlier “GPUI binary-cell editing” section below: those checks were source/build only at that time; this section records the later successful interaction.
- Source blobs: `table_data_edit.rs` `65e51599789f0c7568829a7cbb944e3e0c906cfc`; `table_data_edit/values.rs` `3907c20a81beaa9dfa5a726e9741561428de04fc`; `table_data_edit_view.rs` `676359ed668fb523ecec0fea8075c459539e2bec`; `table_data_edit_view/actions.rs` `1477123fd1b91be9a4431a3d298d55c277375281`; `table_data_edit_view/binary_editor.rs` `5fe2e6d799aecdbcf69ea4d43f6fcccf6696d317`.
- Reproduction/fix: SQLite returned uppercase `BLOB`, but the binary editor type predicate matched lowercase aliases only. Normalize the type before matching; split the binary editor view into a focused module and stack its textarea, guidance and actions vertically. Scalar edits remain in the compact single-line layout.
- Fixture/runtime: isolated writable DB under `/tmp/db-pro-gpui-binary-runtime-20261203`; Xvfb and app data were isolated per run. The `edit_fixture` row began with payload `00ffaa` and empty bytes in `empty_payload`. Entering `a1b2` and `c3d4` on separate textarea lines, staging and applying produced SQLite `hex(payload)=A1B2C3D4`; later staged `deadbeef` and `cafebabe` values were discarded and direct SQLite reads remained `A1B2C3D4`. NULL remained separately displayed as `NULL`, while empty bytes displayed as `\\x`.
- UX review: before correction the BLOB editor was visibly one line. After correction, the GPUI Kit textarea rendered at 132 px with separate label, actions and concise notation/empty-vs-NULL guidance; two-line input was visible and accepted. Captures visually inspected in Light/Dark at 1280×800, 1440×900 and 1920×1080: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-workspaces/table-edit-binary-editor-{1280x800,1440x900,1920x1080}-{light,dark}.png`; typed/staged/applied/discarded evidence is in the same directory as `table-edit-binary-multiline-1280x800-light.png`, `table-edit-binary-staged-1280x800-light.png`, `table-edit-binary-multiline-applied-1280x800-light.png`, and `table-edit-binary-discarded-1280x800-light.png`.
- Verification: targeted stable rustfmt PASS; `cargo +stable check --locked --all-targets -p db-pro-gpui` PASS; matching Clippy with `-D warnings` PASS; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked -p db-pro-gpui` PASS; scoped clean-code scan on five changed sources 100/100 with zero findings; final staged/unstaged diff checks and trailing-whitespace scan PASS. No tests were added or run.
- Limits: SQLite only. PostgreSQL `bytea`, Oracle RAW/LOB, invalid/oversized input UI feedback, unknown mutation outcomes, and loading/empty visual states remain pending. At this checkpoint the table still rendered placeholder-looking blank rows; see the later section below for the fix.

## GPUI Kit table preview filler-row UX — 2026-12-03

- Baseline HEAD: `54a6705131e90b311411f010f832becee91b15f7`; app source blobs: `table_data_preview_view.rs` `70ca2aa69ed58e99415221491732013c1fe3f92f`, `table_data_table.rs` `89518fd5f0d125da336275c8b0f447b8432a8d7a`.
- Installed component contract: `gpui-component 0.12.0`, pinned by `Cargo.lock` blob `9c2eed910ee3a1cd87ee017015c7887216e538fe`; `src/table/state.rs` blob `496ca52a94b7f0d8f3158d0fda222024db78b241` computes filler rows to occupy spare height when striping is on. The app delegate returns empty cell text for filler indices.
- UX evidence/root cause: the runtime displayed horizontal striped rows after the “Rows 1–2 of 2” result, visually suggesting extra empty records. Disable striping on the GPUI table preview only; the library then renders the actual rows without filler separators. The table remains bordered and uses the same `DataTable`, sort, selection and edit paths.
- Runtime: isolated SQLite fixture contained two real rows. Post-fix capture showed only those two rows, followed by an unsegmented empty table area; selecting a BLOB cell still displayed selection/edit controls.
- Visual review: inspected Light/Dark at 1280×800, 1440×900 and 1920×1080. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-workspaces/table-preview-short-rows-{1280x800,1440x900,1920x1080}-{light,dark}.png` and `table-preview-short-rows-selected-1280x800-light.png`.
- Verification: targeted stable rustfmt, `cargo +stable check --locked --all-targets -p db-pro-gpui`, matching Clippy with `-D warnings`, locked GPUI build, and scoped clean-code scan (100/100, zero findings) all passed. No tests were added or run; PostgreSQL/Oracle and loading/error/empty states were not runtime-verified in this slice.

## Dependency freshness slice — 2026-12-03

- Baseline HEAD: `54a6705131e90b311411f010f832becee91b15f7`; `Cargo.toml` blob `b780e7e1df577e51425c452d40f5c6f1f9e617f6`; resulting `Cargo.lock` blob `b8f2730b1751d5d0cfa92fc2c649989f174efdae`.
- Raised compatible lockfile packages to current crates.io releases: `futures-lite` 2.7.0, `android_system_properties` 0.1.7, and `lucide-icons` 1.86.0. Cargo metadata reports `futures-lite` MSRV 1.68; `cargo +stable --version` is 1.100.1.
- Verification: `cargo +stable check --locked --workspace` PASS; final `cargo +stable update --dry-run --verbose` reports 0 packages to update. No tests were added or run.
- Remaining newer releases are blocked by declared dependency ranges or upstream constraints: egui/eframe family is pending migration removal; `generic-array` is pinned by `crypto-common`; `keyring`, `muda` and `rfd` need separate compatibility slices. No provider/runtime behavior was changed or verified here.

## Keyring 4 and Linux persistent-store compatibility — 2026-12-03

- Baseline HEAD: `54a6705131e90b311411f010f832becee91b15f7`. Source blobs: root `Cargo.toml` `791da100f137013850476c934b16fd68e2950894`; `Cargo.lock` `d4ebeefe513ab9e6a54554051c5afb077760d107`; `crates/infrastructure/Cargo.toml` `52b6004883ad62799e42c49d8e43ad54fa57d245`; `secret/keyring_vault.rs` `ed2e28026b08f9db16365e7f267f1b66d881f5a2`; `secret/mod.rs` `f2af2e15c151aeab46895984b1956b18bae2bbeb`; `secret/keyring_entry.rs` `9bb5951f2fbe9c8fd54c2e3e71a6ffa7d22e3d55`; `secret/keyring_entry/linux.rs` `18a7405c87d026cdf45f73cfaf4254604a52d438`.
- Upgraded `keyring` 3.6.3 → 4.2.0 (`keyring-core` 1.1.0). Linux uses `linux-keyutils-keyring-store` 1.0.0 as cache and `zbus-secret-service-keyring-store` 1.0.1 as persistent storage. The adapter keeps the old write/rollback, keyutils-first read/cache-fill, and delete behavior; non-Linux targets use the v1 `Entry` API.
- Verification PASS: `cargo +stable check --locked --all-targets -p db-pro-infrastructure`; `cargo +stable clippy --locked --all-targets -p db-pro-infrastructure -- -D warnings`; `cargo +stable check --locked --workspace`; `cargo +stable build --release --locked -p db-pro-native`; scoped clean-code scan on the three changed Rust files (100/100, zero findings); `cargo +stable update --dry-run --verbose` (0 compatible updates).
- Cross-target check: macOS check was attempted but +stable has only `x86_64-unknown-linux-gnu` installed and could not find the target `core` crate. Windows/macOS cross-compilation was therefore not verified. Stable is Rust 1.100.1. No tests were added or run.
- Limits: Linux OS-keyring/Secret Service credential round-trip, persistence after restart, and legacy credential retrieval were not runtime-verified. Keep the migration open until those checks and cross-platform CI evidence are available.

## SQLite database file picker — 2026-12-03

- Updated `rfd` from 0.15.4 to 0.18.0, the latest compatible release checked for this slice; `AsyncFileDialog` is used so browsing does not block the GPUI event loop.
- PASS: `cargo +stable check --locked --workspace`.
- PASS: `cargo +stable clippy --locked --workspace --all-targets -- -D warnings`.
- PASS: `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked -p db-pro-gpui`.
- PASS: `cargo +stable build --release --locked -p db-pro-native` (includes `rfd` 0.18.0 on the shipped native target).
- PASS: `rustfmt +stable --edition 2021 --check crates/gpui-app/src/app/connection_editor_view.rs crates/gpui-app/src/app/connection_fields.rs crates/gpui-app/src/connection_editor.rs crates/gpui-app/src/app/connection_editor_view/sqlite_picker.rs`; `python3 tools/cc-scan.py crates/gpui-app/src/app/connection_editor_view.rs crates/gpui-app/src/app/connection_fields.rs crates/gpui-app/src/connection_editor.rs crates/gpui-app/src/app/connection_editor_view/sqlite_picker.rs --fail-on error` (100/100, zero findings); `git diff --check` and `git diff --cached --check` passed.
- PASS: Xvfb runtime screenshots of the SQLite editor in Light/Dark at 1280×800, 1440×900 and 1920×1080. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-sqlite-picker/`.
- Not verified: clicking Browse did not open a native dialog under this Xvfb session; file selection/cancel and real desktop dialog integration remain pending. No tests were added or run, and no database provider connection was exercised.

## Legacy egui ER node-position import — 2026-12-03

- Added the latest registry `ron` 0.12.3 as a direct GPUI dependency; `cargo search ron --limit 1` returned 0.12.3. `cargo +stable update --dry-run --verbose` reports 0 packages to update; newer eframe/egui and muda releases remain in their separately tracked compatibility/removal slices.
- The GPUI startup reads the existing platform eframe `app.ron`, extracts only `dbpro.native.er-layouts-v1` node positions, and stores them under per-connection keys in the existing metadata `settings` table. GPUI per-focus rows are checked first and therefore override the imported fallback. No schema version migration or eframe dependency was added.
- PASS: `cargo +stable check --locked --all-targets -p db-pro-gpui`.
- PASS: `cargo +stable clippy --locked --all-targets -p db-pro-gpui -p db-pro-runtime -p db-pro-infrastructure -- -D warnings`.
- PASS: `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked -p db-pro-gpui` and `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`.
- Runtime: an isolated RON fixture imported one legacy connection layout into metadata SQLite. With an isolated SQLite database containing `main.customers` and `main.orders`, the GPUI diagram showed their legacy spacing; a saved per-focus layout then overrode those fallback coordinates.
- Visual review: Light/Dark ER captures inspected at 1280×800, 1440×900 and 1920×1080. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-legacy-layout/`.
- Limits: legacy viewport zoom/pan remain unmigrated because the new canvas is a bounded per-focus neighborhood. Windows/macOS import paths and PostgreSQL/Oracle ER runtime remain unverified. No tests were added or run.

## Oracle foreign-key metadata for GPUI schema views — 2026-12-03

- Baseline HEAD: `54a6705131e90b311411f010f832becee91b15f7`. Working-tree blobs: `oracle/mod.rs` `b3c51edc78580df5e2bed7536802e2700b750c2f`; `oracle/schema.rs` `0a367f915bd27a87646f107f7d47f07b33f46735`; `oracle/schema_foreign_keys.rs` `6dd950e2bbf309dc9da0984003517c6e11089ddb`.
- Added FK introspection by joining `ALL_CONSTRAINTS` child/reference rows and matching `ALL_CONS_COLUMNS.POSITION`; returns ordered source/target column pairs for constraints owned by the current schema. Oracle catalog field semantics are documented for [`ALL_CONSTRAINTS`](https://docs.oracle.com/en/database/oracle/oracle-database/21/refrn/ALL_CONSTRAINTS.html) and [`ALL_CONS_COLUMNS`](https://docs.oracle.com/en/database/oracle/oracle-database/26/refrn/ALL_CONS_COLUMNS.html).
- UX: existing GPUI Kit relation list and bounded FK neighborhood consume this metadata; no new controls or framework-specific UI code. Foreign-key DDL remains disabled. Oracle documents the referential action as `ON DELETE` only; omitted action prevents deleting referenced keys ([constraint reference](https://docs.oracle.com/en/database/oracle/oracle-database/19/sqlrf/constraint.html)).
- PASS: `cargo +stable check --locked --all-targets -p db-pro-infrastructure`; `cargo +stable clippy --locked --all-targets -p db-pro-infrastructure -- -D warnings`; targeted `rustfmt +stable --edition 2024 --check`; scoped `tools/cc-scan.py` on three changed files: 100/100, zero findings; `git diff --check HEAD` and staged diff check.
- Not verified: no Oracle server/runtime or UI capture was used; no tests were added or run. Cross-schema target nodes are absent when the referenced owner is outside the current-schema introspection result. SQLite/PostgreSQL behavior was not changed.

## Oracle schema overview across accessible owners — 2026-12-03

- Baseline HEAD: `54a6705131e90b311411f010f832becee91b15f7`. Working-tree blobs: Oracle `schema.rs` `b720cdb1d30708c8914ee7b76f9c4d4199b8aa34`; `schema_foreign_keys.rs` `bcd177ed9784c08c538459aec50e744443a33977`; GPUI `schema_overview_view.rs` `c9cd1cc46452331a40fcb344438eef0d60b1f3cf`.
- Oracle catalog now loads tables/columns/PK/FK for all owners visible through `ALL_TABLES`; Oracle documents this view as tables accessible to the current user ([reference](https://docs.oracle.com/en/database/oracle/oracle-database/21/refrn/ALL_TABLES.html)). FK ordering/grouping includes owner. The existing GPUI virtual directory searches owner and table, displays `owner.table`, and sends schema/table to row preview. Empty state now describes accessible tables generally.
- UX review: one filterable virtual directory preserves context and avoids a second schema picker. Catalog visibility is unchanged by grants; Oracle DDL stays disabled. Latest published `oracle-rs` remains 0.1.7 (`cargo +stable info oracle-rs`; MSRV 1.70), so no dependency bump was available.
- Stable toolchain: `rustc +stable --version` / `cargo +stable --version` returned 1.100.1; Rust's official release list identifies 1.100.1 (2026-11-27) as the latest stable release at this checkpoint ([announcement](https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/)).
- PASS: `cargo +stable check --locked --all-targets -p db-pro-infrastructure -p db-pro-gpui`; matching Clippy `-D warnings`; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked -p db-pro-gpui` and with `--release`; targeted rustfmt; scoped clean-code scan 100/100, zero findings.
- SQLite runtime: empty schema overview visually checked in Light/Dark at 1280×800, 1440×900 and 1920×1080. Captures: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-schema-visibility/empty-<size>-<theme>.png`. The first XTest Python harness segfaulted because its `ctypes` signatures were undeclared; the corrected injector worked and GPUI stayed alive. No Oracle connection was available. Tests were not added or run.
- Limits: Oracle catalog behavior, duplicate table names across owners, cross-schema FK graph edges, and normal/loading/error states remain unverified. The empty-state capture proves SQLite UI layout only, not Oracle provider data.

## Transitional egui dependency refresh — 2026-12-03

- Current registry/toolchain evidence: `cargo +stable info eframe`, `egui`, `egui_kittest` report 0.38.0; `muda` reports 0.22.0; `gpui-component` reports 0.12.0. `rustc +stable --version` is 1.100.1, the exact `rust-toolchain.toml` pin and latest stable release at this checkpoint ([Rust release](https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/), [egui 0.38.0](https://github.com/emilk/egui/releases/tag/0.38.0), [muda 0.22.0](https://github.com/tauri-apps/muda/releases/tag/muda-v0.22.0)).
- PASS: `cargo +stable check --locked --workspace --all-targets`; `cargo +stable clippy --locked --workspace --all-targets -- -D warnings`; capture-feature check and Clippy for `db-pro-native`; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked --features capture -p db-pro-native`; matching GPUI release build; targeted rustfmt.
- PASS: `.skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` reported 0 fail / 7 heuristic warnings. The Oracle `ordinal` parse warning is unchanged from baseline; existing large-file/clone warnings are outside this slice.
- PASS: six Welcome-screen captures at exact dimensions, Light/Dark, stored at `/home/vietis/.agents/outputs/db-pro/artifacts/egui-038-refresh/`. Capture was isolated with `/tmp/db-pro-egui-038-data` and Xvfb; no test runner was used.
- Dependency dry-run: zero compatible package updates; `generic-array` 0.14.9 remains unavailable under current upstream version constraints. `muda` macOS target compatibility is source-patched from its release API but not cross-compiled (only `x86_64-unknown-linux-gnu` is installed).
- Limits: the captures cover Welcome only. PostgreSQL/Oracle provider runtime, remaining GPUI state matrices, and full GPUI cutover/egui removal are still open.

## GPUI table structure disclosure — 2026-12-03

- Baseline HEAD: `8fb95b86d2c50594e819d83ddfe0860ffecc2bd2`. Source blob IDs: `query_workbench.rs` `daa7bd650fa4d4c3f6200cfd1444c069e6fb923b`; `table_data_preview.rs` `5e9b595ab1cbcfc55c655d5a9b235b49b5538f2f`; `table_data_preview_view.rs` `4c7bd4b97f6ee0be6925f03b36e88c67af0a57ed`; `table_data_structure_view.rs` `b0b975d7159f62290cf088e1bcac38c10540d5d7`.
- UX review: a single `Structure` disclosure stays closed by default so rows retain the available space. Metadata uses a bounded 230 px scroll area; the separate 144-line renderer shows columns, PK, indexes, FK mappings/actions and checks, including explicit empty/loading/error messages. It reuses `UiTableInfo`, so no new provider path or screen navigation was added.
- PASS: `cargo +stable check --locked --all-targets -p db-pro-gpui`; `cargo +stable clippy --locked --all-targets -p db-pro-gpui -- -D warnings`; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked -p db-pro-gpui`; matching `--release` build; `rustfmt +stable --edition 2024 --check` on the four changed Rust files; `.skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` reported 0 fail / 7 inherited heuristic warnings. No tests were added or run.
- Runtime visual evidence: SQLite fixtures with populated metadata, an empty table, and a row-load error. Normal structure view inspected in Light/Dark at 1280×800, 1440×900 and 1920×1080; scrolled metadata and empty/error views inspected at 1280×800. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-structure/`.
- Limits: loading is implemented but was too brief to capture. The error capture is a row query failure while cached structure remains available, not a `LoadTableInfo` failure. No PostgreSQL or Oracle runtime was used; this slice does not qualify provider behavior. Feature migration remains `IMPLEMENTING`.


## Oracle Structure metadata — 2026-12-03

- Baseline HEAD: `8fb95b86d2c50594e819d83ddfe0860ffecc2bd2`; source blobs are recorded in F49.
- Runtime: disposable Oracle 26ai (`gvenzl/oracle-free:23-slim-faststart`) with isolated `DBPRO_META` user. `DB_PRO_ORACLE_HOST=127.0.0.1 DB_PRO_ORACLE_PORT=15219 DB_PRO_ORACLE_SERVICE=FREEPDB1 DB_PRO_ORACLE_USER=DBPRO_META DB_PRO_ORACLE_PASSWORD=... cargo +stable test --locked -p db-pro-infrastructure --test oracle_live -- --ignored --nocapture` → 1 passed / 0 failed / 0 ignored, exit 0. Verified the table's PK, unique/check constraints, user-index column order, omission of PK backing index, and column C150 in a 150-column table. The `--rm` container was stopped after verification.
- PASS: `cargo +stable check --locked --all-targets -p db-pro-infrastructure`; `cargo +stable clippy --locked --all-targets -p db-pro-infrastructure -- -D warnings`; targeted rustfmt; `git diff --check HEAD` (before plan updates).
- UI/UX: the collapsed Structure disclosure was previously inspected on SQLite at Light/Dark 1280×800, 1440×900 and 1920×1080. This provider-only change reuses that UI; no new UI layout was introduced. Oracle-specific captures were not collected.
- Open P1: `oracle-rs 0.1.7` ordinary query results above 100 rows are truncated because `fetch_more` returned no rows in a live 250-row reproduction. SQL paging in this increment is limited to catalog reads; see F48.
- PostgreSQL provider runtime, Oracle row preview/filter/sort/edit, and remaining provider visual states are still pending.

## Oracle multi-batch query correctness — 2026-12-03

- Exact baseline HEAD: `8fb95b86d2c50594e819d83ddfe0860ffecc2bd2`. Modified source blobs: root `Cargo.toml` `d822479ae4fa9d6737572cc1a868984234ac7739`; `oracle/query.rs` `a9f2dc26eb57a4c0cc89a654fe3a1e114433e6e0`; `oracle/schema.rs` `44d915cee11debe8a27c83858dddac7ad6e83563`; `oracle_live.rs` `3a568961ac2e01b5b92e5e4340ea2cc3967cdec4`; `vendor/oracle-rs/Cargo.toml` `1adebba85ba13b590d96f3550185fa4d2eaf4587`; vendored `connection.rs` `fdd42b77a25bfe2ae84774a3488ab311ad802ccb`, `messages/fetch.rs` `0a3f11023e6b0edb5802140c3b4101a6e28afd9c`, `statement.rs` `1e044ebd37c5c9074ad1d11cb397c16bb10cb062`, `constants.rs` `9afbe9c49555fb4264976ad42bb527802245c734`, `types/date.rs` `25801873cf3e51e23beab109644a807526557008`, and `types/mod.rs` `96486228ecbddde1ef2086342a112108bf552512`.
- Package: registry `oracle-rs 0.1.7` remains the latest version of this async driver. A focused local path patch carries protocol corrections from `irodori-table/irodori-extension-oracle` commit `e4bde2100a67d34a2272c66ea68759a24326982b`; provenance and patch inventory are in `vendor/oracle-rs/PATCHES.md`. The app passes the previous row into `fetch_more_after` to preserve repeated-column values and releases an open cursor when its row cap stops fetching.
- PASS: `cargo +stable test --manifest-path vendor/oracle-rs/Cargo.toml --locked --lib` → 310 passed / 0 failed / 0 ignored, exit 0.
- PASS: Oracle 26ai live `oracle_live` → 1 passed / 0 failed / 0 ignored, exit 0. The integration assertion reads 250 generated rows; the repeated column remains `7` at rows 100 and 101, and row 250 decodes as `250`. The same run retained PK/index/check and 150-column catalog assertions.
- PASS: `cargo +stable check --locked --all-targets -p db-pro-infrastructure`; `cargo +stable clippy --locked --all-targets -p db-pro-infrastructure -- -D warnings`; first-party targeted rustfmt; scoped clean-code scan 100/100, 0 findings.
- The vendor-wide rustfmt check is not clean under current stable rustfmt because it would reformat thousands of lines of the pinned upstream source; the vendor is kept unchanged except for upstream patch hunks and provenance. Full diff-ratchet scan passes with 0 failures / 6 inherited heuristic warnings; the scoped first-party `cc-scan --fail-on error` is 100/100 with 0 findings.
- Performance audit `bash .skills/perf-audit/scripts/perf-scan.sh db` → WARN (0 passed / 1 warning), because the script only measures PostgreSQL/SQLite queries and has no Oracle adapter. This is not Oracle performance evidence.
- Driver selection: Oracle's newer `oracledb 26.0.0-beta.6` is vendor-maintained but exposes synchronous connection/cursor calls; this slice preserves the async timeout/cancellation contract and uses the published async driver plus a pinned local patch. Reconsider when a fixed async release lands or after a separately verified provider/runtime migration.
- Limits: Oracle 26ai and XE 21c were used live. Oracle 19c, error recovery, cancellation, early row-cap recovery, PostgreSQL runtime, and Oracle row-preview/filter/sort/edit remain pending; this does not complete Oracle provider qualification or the GPUI migration.

## Oracle XE 21c compatibility — 2026-12-03

- Exact baseline HEAD: `8fb95b86d2c50594e819d83ddfe0860ffecc2bd2`. The tested implementation matches the source blobs recorded in “Oracle multi-batch query correctness”: `oracle/query.rs` `a9f2dc26eb57a4c0cc89a654fe3a1e114433e6e0`, `oracle_live.rs` `3a568961ac2e01b5b92e5e4340ea2cc3967cdec4`; Oracle catalog source blobs are recorded under “Oracle table Structure metadata”.
- Fixture: disposable `ghcr.io/gvenzl/oracle-xe:21-slim-faststart`, image digest `sha256:f82bccdf6020d27373fdf0e93046b63eb3f777a0289e329d9839feebaf4555de`; XE 21.3.0, service `XEPDB1`, loopback port 15220, least-privilege `DBPRO_PATCH2` account. Container stopped after verification.
- PASS: `DB_PRO_ORACLE_HOST=127.0.0.1 DB_PRO_ORACLE_PORT=15220 DB_PRO_ORACLE_SERVICE=XEPDB1 DB_PRO_ORACLE_USER=DBPRO_PATCH2 DB_PRO_ORACLE_PASSWORD=... cargo +stable test --locked -p db-pro-infrastructure --test oracle_live -- --ignored --nocapture` → 1 passed / 0 failed / 0 ignored, exit 0, finished in 17.11s. The test read 250 rows across the 100-row fetch boundary (including the repeated value at rows 100/101 and row 250), then verified table/PK/index/check metadata and column C150.
- Setup note: an initial connection attempt preceded listener registration and returned `ORA-12514`; it was not a code failure. A SYSTEM-user run was interrupted because its broad catalog scope was unsuitable for this fixture; the final least-privilege run above passed.
- Limits: this verifies XE 21c only. Oracle 19c, error/cancellation/row-cap recovery, and the wider provider/UI matrix remain pending; Oracle qualification and GPUI migration are not complete.

## GPUI table-edit conflict recovery — 2026-12-03

- Exact baseline HEAD: `8fb95b86d2c50594e819d83ddfe0860ffecc2bd2`. Current UI source blobs: `table_data_edit.rs` `b1e4b2f54f81fac8b4e4e674778762c7dfae3315`, `table_data_edit_actions.rs` `2d045c57602be9f8900d7563850a7a82f76388de`, `table_data_edit_view.rs` `c301e986f25f86a83cfc2583a379300df951f2dd`, `table_data_preview.rs` `67c9f09f9561619c794048581fc6e0b0281f02ff`.
- PASS: `cargo +stable check --locked -p db-pro-gpui`; `LIBRARY_PATH=/tmp/dbpro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`; targeted `rustfmt --check --edition 2021 --config skip_children=true` on the four changed UI files; `git diff --check`; `.skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` (10 pass, 0 fail, 6 heuristic warnings).
- Runtime: current release UI with an isolated SQLite fixture. After staging an edit and deleting its row through another SQLite connection, Apply returned rolled-back `CONFLICT`; the UI displayed the recovery instruction, disabled Apply and further cell editing, and left Discard enabled. Capture: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-browser/edit-conflict/deleted-row-conflict-1280x800-light.png`.
- Not verified: Discard → Reload could not be repeated after the Xvfb display exited; the follow-up display remained alive but its release binary had been removed from the build output. Dark mode, other viewport sizes and the complete loading/error/empty matrix are also pending.
- P1 failed gate (F50): a separate isolated SQLite concurrency run staged `alpha staged`, externally changed the same field to `external`, and then applied; the stored field became `alpha staged` without conflict. Source blobs for the update path: `mutation.rs` `f74c69f87a6e3a4cacfb1ef0de45827abb0ac046`, `table_data_service.rs` `43006338789241480c36de12c461a6f8d6d6a51a`, `table_mutation_execution.rs` `faaa8ddef1518ce6ba0ea7b8681561921542e7f4`, `runtime_schema_types.rs` `a0126b5d6df023ed7a0a5035a55823e1afd018bc`, `translate_cmd.rs` `1324d935de36724239def4dede590e48bb6c2232`. Update SQL checks primary key identity only; staged original values do not reach the mutation predicate. PostgreSQL and Oracle were not tested and are not inferred.
- No tests were added or run. Keep the migration in `IMPLEMENTING`; the UI retry dead-end is fixed locally, but data-integrity F50 and provider qualification remain open.

## GPUI table-edit optimistic concurrency — 2026-12-03

- Exact baseline HEAD: `8fb95b86d2c50594e819d83ddfe0860ffecc2bd2`. Current source blobs: `table_mutation_state.rs` `f98e4b9ec41d09e54f749eddee75e16c2f9532de`; `sql_builder/mutation.rs` `50760ed5771ec2e4ec33b0e50e0fead3191e3542`; `table_data_service.rs` `4370f103eabc09f79862d84efbd8a5de6b72517f`; `table_mutation_execution.rs` `85d48db6e643da0e4c6c63568d7fbf11f3e1da07`; `ports/dialect.rs` `0c8e6c4686735d47af259fb339aa05f489bbb211`; `runtime_schema_types.rs` `80e0e57911a65d3aa7b0b1e05f483ccf2197a007`; focused translator `table_mutation.rs` `4d744a9faeb1ab5ba7b6a627822a90c43df468cd`; dispatch `translate_cmd.rs` `c9b5f6192e12c15b788eec31794de4c82a92e0b4`; SQLite connector `b239f05a5fe892241eb01e5d0929b3e53b1214b1`; PostgreSQL connector `4327fbc6431eaa8bbda72a1c2c40890dc34db8e4`; Oracle connector `4d391cb83aa89be0c6c75810c9e9061f9f8b00ed`; SQLite regression `001ccbc84b86dc28dae4988a6d70dac2dd0341c6`; PostgreSQL live regression `88da8a92f2088119f9d91f72cec5e70a0e0c9883`; GPUI preview `34f699987c815137ae9803ca9b1305b3d33b2db3`.
- Change: original cell values now travel from staged UI edits through protocol and adapter into conditional update SQL. The update predicate checks primary-key identity and each edited field's expected original value; null uses `IS NULL`. Dialects provide JSON/LOB equality where ordinary SQL equality is unsuitable. Stale rows return a rolled-back `CONFLICT`.
- PASS: `cargo +stable check --locked --workspace`; `cargo +stable clippy --locked --workspace --all-targets -- -D warnings`; targeted core, adapter and app regression tests (1 each); infrastructure `update_` filter (6 unit tests, 1 `update_row` integration test, and 1 SQLite concurrency regression passed; PostgreSQL live test ignored by this filter); `.skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` (10 pass, 0 fail, 6 heuristic warnings); `git diff --check`.
- Workspace test gate: initial `cargo +stable test --locked --workspace` failed at link because the host lacks unversioned `libxkbcommon-x11.so`. Retried with `LIBRARY_PATH=/tmp/db-pro-gpui-link`; `db-pro-app` ran 809 passed / 1 failed / 0 ignored, and the workspace command exited 101 before remaining packages. Failure: `app::ide_workspace::tests::shell_tasks_stream_and_cancel_579` expected `Some(Some(0))`, got `Some(Some(2))` at `crates/app/src/files/tests/ide_workspace_tests.rs:343`. The file is unchanged in this diff; isolated rerun reproduces the failure. Baseline status is not verified.
- Live provider evidence: SQLite staged `alpha staged`, externally changed the same field to `external`, then Apply; transaction returned rolled-back `CONFLICT` and preserved `external`. PostgreSQL 18.7 live regression passed the same scenario and JSON assignment/comparison checks. Oracle XE 21c existing query/catalog integration test passed earlier in this increment, but does not exercise mutation.
- UI runtime: isolated SQLite fixture reproduced the same-field conflict; GPUI displayed recovery guidance with Apply/edit disabled and Discard available. Discard → Reload then showed the external value. Light capture paths: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-browser/edit-conflict/concurrent-update-conflict-1280x800-light.png` and `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-browser/edit-conflict/concurrent-update-conflict-reloaded-1280x800-light.png`.
- Oracle limitation: Oracle mutation execution is explicitly rejected by the connector transaction gate pending verified transaction semantics. Its dialect predicate has source/unit coverage only; this is not evidence that Oracle table editing works. Oracle mutation runtime, and broader edit-state Light/Dark/viewport coverage remain pending. Migration stays `IMPLEMENTING` with F50's Oracle provider gate open.

## Dependency refresh: `muda` 0.22.1 — 2026-12-03

- Baseline HEAD: `f4215c48035e5fe3b11f81659ef079df953291a7`. `Cargo.lock` blob after update: `9c7912d2a1075f45936a00c7d79475915472dc5b`.
- Registry evidence: `cargo search muda --limit 1` reports 0.22.1; `cargo info muda@0.22.1` reports `rust-version: 1.92`. `cargo update -p muda` advanced the lock from 0.22.0 to 0.22.1. The subsequent full `cargo update --dry-run --verbose` reports 0 compatible packages to update. `cargo info generic-array@1.4.5` reports the latest overall major; 0.14.9 is the newest old-API line and the lock remains pinned at 0.14.7.
- PASS: `cargo +stable check --locked -p db-pro-native`; `cargo +stable clippy --locked --all-targets -p db-pro-native -- -D warnings`; standalone published `muda 0.22.1` package check with stable Rust for `x86_64-apple-darwin`, `--no-default-features`, `--locked`.
- Cross-target limitation: `cargo +stable check --locked --target x86_64-apple-darwin -p db-pro-native` reached dependency compilation but failed in `ring` because the host `cc` compiler lacks Apple `-arch` and deployment-target flags/toolchain. The standalone `muda` check does not claim the full application integration compiles for macOS. The stable Rust Apple target component was installed for this verification; its presence is recorded in `/home/vietis/.agents/TOOLS.md`.
- No tests ran for this lockfile-only patch release. F7 remains open for separately constrained major/API upgrades and the `generic-array` upstream pin.
- Dependency path evidence: `cargo tree --locked -i generic-array@0.14.7 --workspace` shows old-API consumers in SQLx MySQL, GPUI `oo7`, and the Oracle crypto stack; `crypto-common 0.1.7` requires `=0.14.7`. This is a coordinated crypto dependency migration, not a lockfile-only update.

## PostgreSQL custom query schema runtime smoke — 2026-12-03

- Baseline HEAD: `ec509cc706970fd577d6f4cc541b9ef59b75eb55`. Source blob IDs: `crates/gpui-app/src/query_workbench/schema.rs` `8c0ae7502092a700cc08591cff9d3681056016b1`; `crates/core/src/application/query_schema.rs` `5fd01427be444246ffb814ed93c3a2964c83463c`; `crates/infrastructure/src/postgres/search_path.rs` `5a4cdb0bcf10e8647ed1ca52ce8a9cb2759bbc9e`.
- PASS: disposable PostgreSQL 18 container on `127.0.0.1:5432` had `public.schema_probe='public'` and `analytics.schema_probe='analytics'`. A temporary runtime example, removed after execution, ran via `DB_PRO_DISABLE_KEYRING=1 cargo +stable run --locked -p db-pro-runtime --example pg_schema_smoke` → exit 0. Assertions verified schema introspection lists `analytics`, unqualified `SELECT value FROM schema_probe` with selected context `analytics` returns `analytics`, and the following query with no selected schema sees restored `"$user", public` search path. Container was stopped after verification.
- UI limitation: the GPUI process started with isolated app data under Xvfb `:96`, but no X11 window was created, so no visible selector interaction or screenshot was verified. The checklist keeps direct GPUI selection and SQLite default-connection verification open; this runtime API smoke does not close those UI gates.
- No repository tests were added or run. The temporary runtime example was deleted; the disposable connection and data directory were removed.

## GPUI PostgreSQL schema selector and query layout — 2026-12-03

- Baseline HEAD: `3453d1df34755c12b610d15ff999b90189c4029b`. Source blob ID: `crates/gpui-app/src/query_workbench/view.rs` `ff1aa502afd7370cb89ae4b9da88a298afc473b1`.
- UX finding: with a fixed 200 px SQL editor, a live `SELECT value FROM schema_probe` at 1280×800 placed the first result row below the visible viewport. `query_editor_height` now derives the editor height from the window viewport, clamped to 100–200 px, and subtracts 20 px for parameterized queries (80 px minimum). The focused change stays in `query_workbench/view.rs`; no module was expanded or split.
- PASS: `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`; `rustfmt +stable --edition 2024 --check crates/gpui-app/src/query_workbench/view.rs`; `git diff --check`; `python3 tools/cc-scan.py crates/gpui-app/src/query_workbench/view.rs` → 100/100, 0 findings. `.skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` → 10 pass / 0 fail / 6 repository heuristic warnings, all outside the changed UI file. No tests were added or run.
- PostgreSQL 18 live UI: schema selector listed `analytics` and `public`; selecting `analytics` and running unqualified `SELECT value FROM schema_probe` returned the `analytics` row. Success captures cover Light and Dark at 1280×800, 1440×900 and 1920×1080. Loading (`pg_sleep(5)`), missing-table error, and new-query empty states were captured at all three viewports in Light mode.
- Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-pg-schema/` (`schema-result-*`, `gpui-schema-selector-open-1280x800-light.png`, `empty-*`, `error-*`, `loading-*`).
- UX review: the searchable selector remains adjacent to query controls and keeps `public` as the default; its dropdown exposes both schemas and a search field. Adaptive editor height leaves the first result row visible at 1280×800 while granting more SQL space on taller windows. No UI source was changed beyond the editor sizing rule.
- Limits: PostgreSQL cancellation/destructive confirmation, SQLite default schema behavior, and Oracle selector/runtime remain separate open gates. This does not close the GPUI migration.

## Oracle atomic row mutations and DML commit — 2026-12-03

- Baseline HEAD: `251723df044cb5c493b2e101aee950a696c5c036`. Source blobs: Oracle connector `crates/infrastructure/src/oracle/connector.rs` `9dbdc43a8583097ada6e68b1c0fc953b0c5dc9e2`; query bind mapping `crates/infrastructure/src/oracle/query.rs` `a4751c169a7d49f5105d8de684af0d4eea2eab20`; atomic transaction runner `crates/infrastructure/src/oracle/transaction.rs` `e0e4ae5c019c32ab88caf43509760b284995b78a`; transaction failure cleanup `crates/infrastructure/src/oracle/transaction_failure.rs` `bd409f04f09b90e03b56b5873e6b337e046b211a`; Oracle capability preset `crates/core/src/domain/capabilities/capability_presets.rs` `cf8380f96160e8be4ff96b57a0fcecb0222f97c0`; live regression `crates/infrastructure/tests/oracle_transactions.rs` `439d04694d58848f091249906a6a06429528708a`.
- Scope: enable table insert/update/delete only for single-column primary-key scalar edits. Each preview edit batch commits on success, rolls back on SQL failure or zero-row optimistic conflict, and discards the session if timeout/commit outcome is unknown. Successful single-statement DML from the query runner commits before returning because Oracle explicit/multi-statement transactions remain unsupported.
- Oracle fixture: disposable `gvenzl/oracle-free:23-slim-faststart`, container `db-pro-oracle-tx-check`, bound to `127.0.0.1:15219`, no volume. Its `DBPRO_META` test user and database were created only inside this disposable container.
- PASS: ignored live Oracle tests `oracle_live` and `oracle_transactions` → 2 passed / 0 failed. The transaction regression used two connections: an external update was visible without manual `COMMIT`; stale same-field edit returned `Conflict` and preserved the external value; a prior statement in that batch rolled back; SQL failure rolled back the preceding statement; successful update/insert/delete committed and were readable afterward.
- PASS: `cargo +stable check --locked --all-targets -p db-pro-core -p db-pro-infrastructure -p db-pro-gpui`; `cargo +stable clippy --locked --all-targets -p db-pro-core -p db-pro-infrastructure -p db-pro-gpui -- -D warnings`; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --locked --release -p db-pro-gpui`; targeted stable rustfmt; `git diff --check`; scoped `cc-scan` 100/100, 0 findings; clean-code diff ratchet 10 pass / 0 fail / 6 existing repository heuristic warnings outside this change.
- UX review: no view/component code changed. Oracle now reveals the existing GPUI Kit staged row-edit flow and the same conflict recovery used by other providers; unsupported composite keys and JSON/LOB values remain gated. No Oracle UI screenshot was collected in this backend slice, so its full loading/error/empty and Light/Dark viewport matrix stays open.
- Limits: Oracle commit-timeout/rollback-failure session discard was not fault-injected; Oracle 19c, default-schema restore on query failure/timeout, query parameter errors, table-preview/filter/sort UI and full Oracle edit-state visuals remain pending. This closes F50's Oracle backend mutation gate only, not Oracle qualification or GPUI cutover.

## Oracle GPUI connection secrets and table browsing — 2026-12-03

- Baseline HEAD: `be12b8f5caf7efc2c9c768801a9bb80564a219dc`. Current source blob IDs: `connection_service.rs` `2612bf5d2fbb2841678a353c6a07e6c6d2343eab`; `sql_builder/read.rs` `1532b08e723fc1452cb8990c227cb2b466257a66`; `ports/dialect.rs` `e1c43144b82d998fa572142078929248d1a6481e`; connection provider regressions `connection_service_provider_tests.rs` `26bcb71e3e08cd20f0922f9418cf3070dbbc7190`; Oracle dialect `connector.rs` `fc339d496249d2b51d606d7e1c86026ba067ab67`; Oracle dialect tests `connector_tests.rs` `aa8e67a014a7cddfd7a852a7571c73379a5135f4`.
- Findings: saved Oracle connections were not classified as secret-backed, so open sent an empty password and returned `ORA-01017`. The table query builder used generic `LIMIT/OFFSET`, and Oracle text filtering inherited invalid `CAST(... AS TEXT)`. Oracle pagination uses positional binds, so `OFFSET` must receive the first value and `FETCH NEXT` the second.
- Changes: store/retrieve Oracle database passwords with existing `SecretStore`; add per-dialect pagination value ordering while preserving the default order for other providers; render Oracle pagination as `OFFSET … ROWS FETCH NEXT … ROWS ONLY`; render Oracle text matching with `TO_CHAR`.
- PASS: `cargo +stable test --locked --quiet -p db-pro-core oracle` → 3 passed / 0 failed / 0 ignored; `cargo +stable test --locked --quiet -p db-pro-core --lib` → 585 passed / 0 failed / 0 ignored. `cargo +stable test --locked -p db-pro-infrastructure oracle_table_pagination -- --nocapture` → 1 passed / 0 failed / 0 ignored; `cargo +stable test --locked -p db-pro-infrastructure oracle_text_filter -- --nocapture` → 1 passed / 0 failed / 0 ignored; `cargo +stable test --locked --quiet -p db-pro-infrastructure --lib oracle::connector::tests` → 3 passed / 0 failed / 0 ignored.
- PASS: `cargo +stable clippy --locked --all-targets -p db-pro-core -p db-pro-infrastructure -- -D warnings`; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui`; `rustfmt +stable --edition 2021 --check crates/core/src/application/connection_service.rs crates/core/src/application/sql_builder/read.rs crates/core/src/application/tests/connection_service_provider_tests.rs crates/core/src/ports/dialect.rs crates/infrastructure/src/oracle/connector.rs crates/infrastructure/src/oracle/tests/connector_tests.rs`; `git diff --check`; `python3 tools/cc-scan.py crates/core/src/application/connection_service.rs crates/core/src/application/sql_builder/read.rs crates/core/src/application/tests/connection_service_provider_tests.rs crates/core/src/ports/dialect.rs crates/infrastructure/src/oracle/connector.rs crates/infrastructure/src/oracle/tests/connector_tests.rs` → 100/100, 0 findings; `bash .skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci` → 10 pass / 0 fail / 6 existing warnings outside changed paths. The first release-build attempt without `LIBRARY_PATH` failed because this host lacks unversioned `libxkbcommon-x11`; the retry above passed using the existing `/tmp` alias.
- FAIL, unrelated library coverage: `cargo +stable test --locked --quiet -p db-pro-infrastructure --lib` → 244 passed / 3 failed / 9 ignored. Failures: unchanged MySQL static assertion `mysql_text_execute_uses_raw_sql_not_prepared_query`; unchanged SQLite `interrupted_statement_in_caller_open_transaction_reports_actual_transaction_state`; unchanged SQLite `revoked_transaction_interrupts_active_statement_and_rolls_back`. Both SQLite failures reproduce individually. These were not compared against baseline, so they are not claimed as inherited or as regressions from this slice.
- Runtime: disposable `gvenzl/oracle-free:23-slim-faststart` (26ai), `DBPRO_META`, no volume. GPUI used isolated `/tmp/dbpro-oracle-ui-data`; the saved Oracle connection successfully opened and introspected 52 tables. `PREVIEW_FIXTURE` returned rows 1–3/3; `LABEL contains amm` returned `gamma`; Clear restored all three rows; descending ID sort returned 3, 2, 1. The container, app and Xvfb were stopped after verification.
- UI/UX: Light 1280×800 captures are under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-connection/`: `oracle-connected-fixed-1280x800-light.png`, `table-preview-runtime-fixed-1280x800-light.png`, `table-filter-amm-fixed-1280x800-light.png`, and `table-sort-id-1-1280x800-light.png`. Active filter text and result counts remain visible, and sorting is on the column header. The schema/table picker mixes the selected owner with visible `SYS` objects; a selected-owner default plus an explicit all-visible-schemas scope is a P2 follow-up recommendation. The interactive connection form, Oracle empty/error/loading states and other viewport/theme combinations were not exercised.
- Limits: no PostgreSQL runtime, Oracle 19c, Oracle preview edits, or full Oracle state/visual matrix. GPUI migration remains `IMPLEMENTING`.

## Oracle GPUI named parameters and DML affected rows — 2026-12-03

- Baseline HEAD: `c96acd2100766d751a6a5286d6e2d5d0a28ca454`. Source blobs after the fix: `crates/infrastructure/src/oracle/query.rs` `c7e83057de9139cc028bc8cf4cc6a5d05397ccc6`; `crates/infrastructure/src/oracle/tests/query_tests.rs` `7c9482e9ceae9cfd965519e8fac14ba2b7fd6d47`.
- Failure: Oracle `UPDATE` succeeded but `map_result` reported zero because it counted returned result rows and ignored `oracle-rs::QueryResult.rows_affected`. The adapter now uses `rows_affected` for results without columns and continues to use returned row count for SELECT.
- Unit validation: `cargo +stable test --locked -p db-pro-infrastructure --lib oracle::query::tests::dml_result_reports_rows_affected` → 1 passed, exit 0. `cargo +stable clippy --locked -p db-pro-infrastructure --all-targets -- -D warnings` → exit 0. `rustfmt +stable --edition 2021 --check crates/infrastructure/src/oracle/query.rs crates/infrastructure/src/oracle/tests/query_tests.rs` and `git diff --check` → exit 0. Clean-code scan → 10 pass / 0 fail / 6 existing warnings outside changed files.
- Failed/skipped gates: plain `cargo test ...` selected Rust 1.96.1 and was rejected by the workspace `rust-version=1.100`; rerunning with `+stable` passed. `cargo +stable fmt --all -- --check` reports formatting differences in many untouched workspace files; the changed Rust files pass targeted rustfmt. The first release link attempt lacked unversioned `libxkbcommon-x11`; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +stable build --release --locked -p db-pro-gpui` passed.
- Oracle 26ai runtime: GPUI ran at 1280×800 Light against a disposable Kiri `gvenzl/oracle-free:23-slim-faststart` container and isolated `/tmp/dbpro-oracle-ui-data`. `SELECT :value FROM dual` with `42` completed with one result row. A bound `UPDATE param_fixture SET label = :value WHERE id = 1` with `after` completed; runtime query history recorded `success=1`, `row_count=1`, and an independent SQLPlus session read back `after`. Capture: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-parameters/oracle-dml-bound-parameter-1280x800-light.png`.
- UX review using `frontend-ui-engineering` and `ui-design-review`: no UI code changed. The parameter field is grouped under the SQL editor and the run action/status make the single-query execution clear; no additional control was needed for this slice.
- Limits: Oracle empty-string and parameter-error behavior, PostgreSQL parameter runtime, Oracle 19c, and the full UI state/theme/viewport matrix remain open. The Oracle fixture container and GPUI/Xvfb processes were stopped after runtime checks.
## Connections screen polish — 2026-12-03

- Source baseline: `c482ebb9c598588cb4c46a307cea9a794e6ce9d9`; changed source blobs: `crates/gpui-app/src/app.rs` `05e9ec48c4e99e86174873e27b1d19f473b8b58c`, `crates/gpui-app/src/app/connection_list_view.rs` `ee4dbfde4266181c5c8767a74d96fa7a3cd5b50a`.
- UI change: saved connections now use separated card rows with database and endpoint hierarchy; the empty list offers a direct create action; a single saved connection uses singular copy.
- PASS: `cargo +1.100.1 check -p db-pro-gpui` (exit 0); `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +1.100.1 build -p db-pro-gpui` (exit 0); `rustfmt +stable --edition 2024 --config skip_children=true --check crates/gpui-app/src/app.rs crates/gpui-app/src/app/connection_list_view.rs` (exit 0); `python3 tools/cc-scan.py crates/gpui-app/src/app.rs crates/gpui-app/src/app/connection_list_view.rs` (100/100, 0 findings); `git diff --check` (exit 0). No tests run.
- Runtime evidence: Light populated Connections view captured and visually inspected at `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-connections-polish/connections-light-runtime.png`. The desktop compositor tiled the app to 970×1000 despite `DB_PRO_WINDOW_SIZE=1280x800`; the image was cropped to the app surface to avoid unrelated desktop content. Dark mode, empty state and 1440×900/1920×1080 captures remain pending.
- Lifecycle: GPUI migration remains `IMPLEMENTING`; this slice does not close provider or screen-parity gates.
## Query workbench visual hierarchy — 2026-12-03

- Baseline HEAD: `8fe5b587bd2905f4bffcbea7c1787991e4b4aef2`. Changed source blobs: `query_workbench.rs` `2764bfaf9f83d64986f283956432b7dfb3599ec4`; `view.rs` `85aa6416e8a6a679602bf76641061ede419eb27f`; `library_layout.rs` `d99cc3486897f7f1d924de518033441c59ad2f7d`; `saved_queries/view.rs` `a24280fb856e527529197802010a25ae897f60c5`; `history.rs` `26466c54699bcf2d2227d68702e518a47b4f0134`; `parameters_view.rs` `c126e11cd6da49ac7c82cb95dee88925be44cafe`.
- UX change: collapsed Saved queries and Query history now share one row, redundant panel borders/padding are removed, Reload stays beside its section label, and parameter labels use less width. Expanded library panels return to a vertical layout.
- PASS: `cargo +1.100.1 check -p db-pro-gpui`; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +1.100.1 build -p db-pro-gpui`; targeted rustfmt check; clean-code scan for five changed query modules (100/100, 0 findings); `git diff --check`. No tests run.
- Runtime evidence: Light and Dark query screens captured and visually inspected at 1280×800: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-polish/query-light-1280x800.png` and `query-dark-1280x800.png`. The query view opened on a live PostgreSQL 18.7 fixture; the fixture showed no tables and the default `SELECT 1;` editor state.
- Limits: only the collapsed library state was visually checked; expanded state and 1440×900/1920×1080 remain open. This is a UI polish slice, not proof of full GPUI Kit component parity or final egui removal.

## GPUI Query empty-state clarity — 2026-12-03

- Source SHA: `ab1a231c550101bf3a9966a14131a2e64981b736`.
- Reworked the no-output area into a labeled Results region with a bordered, theme-token surface and direct next-step copy; constrained Schema overview to 180 px so it no longer spans the schema column.
- PASS: `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +1.100.1 build --locked -p db-pro-gpui`; per-file `rustfmt +nightly --check --edition 2024 --config skip_children=true crates/gpui-app/src/query_workbench/view.rs crates/gpui-app/src/query_workbench/schema_view.rs`; `git diff --check`.
- Not run: tests. `cargo +1.100.1 fmt` unavailable because rustfmt is not installed for that toolchain; package-wide `cargo +nightly fmt -p db-pro-gpui -- --check` reports pre-existing formatting differences in other package files.
- Runtime visual capture: Light/Dark at 1280×800, 1440×900 and 1920×1080. Artifacts are under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-feedback/` (`query-{light,dark}-{1280x800,1440x900,1920x1080}.png`).
- Scope limit: this is a focused clarity adjustment, not a full visual redesign. Expanded states, other screens, and the complete provider matrix remain open.

## GPUI Kit query workbench components — 2026-12-03

- Source SHA: `44a9dcdf63d0228548fd29e05d460bdb693e9c00`.
- Dùng `Empty` cho trạng thái chưa có kết quả, `Toolbar` cho các nhóm thao tác query/saved/history, `v_resizable` + `ResizablePanel` cho editor/results. GPUI Kit component catalogue: https://gpui-kit.com/component/.
- `DataTable.stripe(false)` loại hàng đệm giả mà Kit vẽ dưới hàng dữ liệu cuối trong bảng có stripe; table preview đã dùng chế độ không stripe.
- PASS: `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +1.100.1 build --locked -p db-pro-gpui`; `rustfmt +nightly --edition 2024 --config skip_children=true` trên ba file query đã đổi; `python3 tools/cc-scan.py` trên ba file → 100/100, 0 findings; `git diff --check`.
- Runtime PostgreSQL: `SELECT 1` trả về đúng một hàng trong GPUI; kéo thanh chia vùng tại 1280×800 Light làm vùng SQL editor cao hơn và giữ results hiển thị. Ảnh empty Light/Dark tại 1280×800, 1440×900, 1920×1080 cùng ảnh sau resize và sau query nằm tại `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-query-resizable/`.
- Chưa chạy tests. Chưa xác minh roving keyboard navigation của Toolbar, native compositor, các trạng thái lỗi/loading và toàn bộ màn hình. Migration vẫn `IMPLEMENTING`.

## GPUI connection form layout — 2026-12-03

- Source SHA: `6efae26d1ac21ccb3d0391c5d613c3cbcfa965ab`.
- Runtime ảnh hiện có tại `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-shell-modularization/connection-editor-1440x900-{light,dark}.png` cho thấy các nút TLS bị cắt ở mép vùng cuộn; các field cũng để thừa khoảng trống lớn phía phải. Đổi field wrapper sang co giãn có min-width 320 px và thêm padding cuối vùng cuộn.
- PASS: `cargo +1.100.1 check --locked -p db-pro-gpui`; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +1.100.1 build --locked -p db-pro-gpui`; `rustfmt +nightly --edition 2024 --check crates/gpui-app/src/app/connection_fields.rs crates/gpui-app/src/app/connection_editor_view.rs`; scoped clean-code scan 2 file (100/100, 0 findings); `git diff --check`.
- Runtime visual: GPUI capture mode với isolated `DB_PRO_DATA_DIR`, Xvfb, `env -u WAYLAND_DISPLAY`, binary `/data/cargo-target/debug/db-pro-gpui`. Đã xem Light/Dark ở 1280×800, 1440×900, 1920×1080 và xem state sau sáu lần wheel-down ở 1280×800 Light. Ảnh: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-connection-form-followup/connection-editor-{light,dark}-{1280x800,1440x900,1920x1080}.png`; ảnh cuộn: `connection-editor-light-1280x800-scrolled.png`.
- Kết quả: field sử dụng hết chiều rộng với ba cột từ 320 px; ở 1280×800 phần dưới form nằm trong vùng cuộn, wheel đưa TLS/environment/SSH/auth/metadata lên đầy đủ và footer không che nội dung. Không phát hiện clipping còn lại trong đường kiểm tra này.
- Giới hạn: chỉ xem form tạo connection với provider mặc định và state scrolled Light ở 1280×800; chưa kiểm tra driver-specific fields, error/test-pending, accessibility hoặc native compositor. Không chạy tests. Migration vẫn `IMPLEMENTING`.

## generic-array compatible patch freshness — 2026-12-03

- Baseline SHA: `4a85fe7c44ee21c5e0392092f8a569c838b6e530` (đầu lát); source SHA: `b585e076cf99de77962985d5303317b314cbe546`.
- `cargo update --dry-run --verbose` ban đầu chỉ còn `generic-array 0.14.7` trong giới hạn hiện tại. `cargo info` xác nhận bản mới nhất của nhánh tương thích là `0.14.9` (overall latest `1.4.5`); direct update bị chặn vì `crypto-common 0.1.7` khai báo `generic-array = "=0.14.7"`.
- Thêm bản source `crypto-common 0.1.7` vào `vendor/crypto-common`, chỉ nới exact pin thành semver `0.14.7`, rồi khóa `generic-array 0.14.9`. Không chuyển sang generic-array 1.x vì graph hiện có consumer `crypto-common 0.1`; `crypto-common 0.2.2` đã dùng `hybrid-array` và không phải thay thế thả vào.
- PASS: `cargo +1.100.1 check --workspace --locked`; `cargo +1.100.1 clippy --locked --workspace --all-targets -- -D warnings`; `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +1.100.1 build --release --locked -p db-pro-gpui`; sau patch, `cargo +1.100.1 update --dry-run --verbose` báo 0 package tương thích cần cập nhật; `git diff --check`.
- Giới hạn: `crypto-common 0.1.7` vẫn phát 17 deprecation warnings vì API generic-array 0.14 bị đánh dấu cũ trong 0.14.9; workspace Clippy vẫn exit 0. Chuyển sang `hybrid-array` cần nâng cả crypto cohort và nằm ngoài lát patch này. Không chạy tests.

## GPUI Connections empty state — 2026-12-03

- Source SHA: `ff7397dfe13003f5701fb2a3d32c0bb370492f4a`.
- Replaced the ad-hoc empty-state box with GPUI Kit `Empty` composition and a bundled `HardDrive` icon. The loaded empty state centers in the available content area; the header keeps Reload and the primary New connection action appears once.
- PASS: `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +1.100.1 build --locked -p db-pro-gpui`; `rustfmt +nightly --edition 2024 --check crates/gpui-app/src/app/connection_list_view.rs`; `python3 tools/cc-scan.py crates/gpui-app/src/app/connection_list_view.rs` (100/100, 0 findings); `git diff --check`.
- Runtime: a fresh `DB_PRO_DATA_DIR` reached the empty state after the real `ListConnections` round-trip. Light/Dark screenshots at 1280×800, 1440×900 and 1920×1080 were inspected: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-connections-empty-followup/connections-empty-{light,dark}-{1280x800,1440x900,1920x1080}.png`.
- Limits: loading/error, hover/focus and native desktop compositor states were not captured; no tests were run. Overall GPUI migration remains `IMPLEMENTING`.

## GPUI table preview empty/error states — 2026-12-03

- Source SHA: `db2d0c3369b06216df40f2605d8acc2d6503ea89`.
- Replaced plain centered messages for empty results and load errors with GPUI Kit `Empty` and `Alert`. Filtered-empty copy points to the existing Clear action; errors retain the provider message inside an alert titled `Could not load table rows`.
- PASS: `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +1.100.1 build --locked -p db-pro-gpui`; `rustfmt +nightly --edition 2024 --check crates/gpui-app/src/query_workbench/table_data_preview_view.rs`; `python3 tools/cc-scan.py crates/gpui-app/src/query_workbench/table_data_preview_view.rs` (100/100, 0 findings); `git diff --check`. No tests were run.
- Runtime: an isolated SQLite fixture completed a saved-connection open, schema lookup and table preview. Empty and dropped-table error states were inspected in Light/Dark at 1280×800, 1440×900 and 1920×1080. Filtered-empty (`name contains no-match`) was inspected in both themes at 1280×800. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-preview-empty-followup/`.
- At this source SHA the loading state remained unchanged; the follow-up below adds the Kit spinner and records its visual matrix. PostgreSQL/Oracle table-preview behavior remains unverified. Overall GPUI migration remains `IMPLEMENTING`.

## GPUI table preview loading indicator — 2026-12-03

- Source SHA: `44e941ea635c5beae253b035ce2487b9660b17bd`.
- Replaced the plain loading label with GPUI Kit `Spinner` beside `Loading table rows…`; the existing pending status and disabled pagination remain visible.
- PASS: `LIBRARY_PATH=/tmp/db-pro-gpui-link cargo +1.100.1 build --locked -p db-pro-gpui`; `rustfmt +nightly --edition 2024 --check crates/gpui-app/src/query_workbench/table_data_preview_view.rs`; `python3 tools/cc-scan.py crates/gpui-app/src/query_workbench/table_data_preview_view.rs` (100/100, 0 findings); `git diff --check`. No tests were run.
- Runtime: held an exclusive lock on the isolated SQLite fixture after schema lookup so the real `LoadTableData` request remained pending; captured Light/Dark at 1280×800, 1440×900 and 1920×1080. The spinner, loading copy and disabled Reload/pagination controls were visible. Artifacts: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-preview-empty-followup/table-loading-{light,dark}-{1280x800,1440x900,1920x1080}.png`.
- Limits: the lock was released when the capture process ended; this proves loading presentation, not query completion under a long-running provider. PostgreSQL/Oracle table-preview behavior remains open; overall GPUI migration remains `IMPLEMENTING`.

## GPUI PostgreSQL table preview — 2026-12-03

- Runtime source SHA: `44e941ea635c5beae253b035ce2487b9660b17bd`; the table-preview view is unchanged through the documentation baseline `65cea214e4d412e88933245da5097ae973f01049`.
- Started a disposable PostgreSQL 18 fixture on `127.0.0.1:55433`, created `public.customers` with three rows, saved a PostgreSQL connection through the GPUI form, opened it, and loaded the table with `View rows`.
- PASS: `SELECT count(*) FROM customers` returned `3`; the runtime logged connection completion and schema introspection (`tables=2`). The preview showed `Rows 1–3 of 3` and all three seeded values.
- Runtime evidence: Light at 1280×800, `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-table-preview-postgres/table-preview-postgres-light-1280x800.png`.
- No automated tests or builds were run; this was provider runtime verification only. The temporary database container and its app-data directory were stopped and removed after capture.
- Limits: only PostgreSQL 18 success was checked at one viewport/theme. PostgreSQL empty/error/loading, Oracle empty/error, and the remaining provider/theme/viewport matrix stay open; migration remains `IMPLEMENTING`.

## GPUI Oracle table preview empty/error — 2026-12-03

- Runtime source SHA: `44e941ea635c5beae253b035ce2487b9660b17bd`; `table_data_preview_view.rs` is unchanged through documentation baseline `588a8c997844afd8eb51b8aff02c5a00c58d07a9`.
- Started a disposable Oracle 26ai fixture with `DBPRO_META.CUSTOMERS` (3 rows), `DBPRO_META.EMPTYPREVIEW` (0 rows) and `DBPRO_META.VANISHING`. GPUI opened the saved connection and introspected 54 tables. After selecting `VANISHING`, the table was dropped before `View rows` to exercise the provider error path.
- PASS: the empty preview showed `Rows 0–0 of 0` and the GPUI Kit Empty message. The dropped table produced Oracle `ORA-00942`, shown inside the GPUI Kit error alert while retaining the provider message.
- Runtime evidence: Light at 1280×800, `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-table-preview-states/oracle-empty-light-1280x800.png` and `oracle-error-light-1280x800.png`.
- No automated tests or builds were run; this was provider runtime verification only. The temporary Oracle container and isolated app-data were stopped and removed.
- Limits: Oracle loading, PostgreSQL empty/error/loading, and the remaining provider/theme/viewport matrix stay open; migration remains `IMPLEMENTING`.

## GPUI PostgreSQL table preview empty/error/loading — 2026-12-03

- Runtime source SHA: `44e941ea635c5beae253b035ce2487b9660b17bd`; `table_data_preview_view.rs` is unchanged through documentation baseline `928d0e8ac37f429da6739453266ed6931b7d0679`.
- A disposable PostgreSQL 18 fixture provided `public.emptypreview`, `public.vanishing` and three `public.customers` rows. Dropping `vanishing` after introspection produced a provider-level missing-relation error. A restricted role and forced RLS policy delayed customer reads with `pg_sleep` so the Table Preview request remained pending long enough to capture.
- PASS: the empty table displayed `Rows 0–0 of 0` and the GPUI Kit Empty message; the dropped table returned `relation "public.vanishing" does not exist` in the GPUI Kit error alert; the pending request showed the Spinner and disabled Reload, then completed with rows 1–3 of 3.
- Runtime evidence: Light at 1280×800 under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-postgres-table-preview-states/`: `pg-empty-light-1280x800.png`, `pg-error-light-1280x800.png`, `pg-loading-light-1280x800.png`, `pg-loaded-light-1280x800.png`.
- No automated tests or builds were run; this was provider runtime verification only. The temporary PostgreSQL container, role/policy and isolated app-data were removed with the fixture.
- Limits: PostgreSQL states were captured only in Light at 1280×800; Oracle loading and the remaining provider/theme/viewport matrix stay open. Migration remains `IMPLEMENTING`.

## GPUI PostgreSQL table filter and sorting — 2026-12-03

- Runtime source SHA: `44e941ea635c5beae253b035ce2487b9660b17bd`; `table_data_preview_view.rs` is unchanged through documentation baseline `6cd906b1844d0132673ba2217b0c2e80ff4d0e78`.
- A disposable PostgreSQL 18 fixture contained `public.previewfilter`: `(1, alpha)`, `(2, beta)`, `(3, gamma)`. GPUI opened the saved connection and loaded the table through Table Preview.
- PASS: `label contains amm` returned only `(3, gamma)` with `Rows 1–1 of 1`; Clear restored `Rows 1–3 of 3`. One GPUI Kit sort-button click selected descending ID and the server-loaded row order was `3, 2, 1`.
- Runtime evidence: Light at 1280×800 under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-postgres-table-preview-states/`: `pg-filter-amm-light-1280x800.png`, `pg-filter-clear-light-1280x800.png`, `pg-sort-desc-light-1280x800.png`.
- No automated tests or builds were run; this was provider runtime verification only. The temporary PostgreSQL container and isolated app-data were removed.
- Limits: only Light at 1280×800 was checked; remaining theme/viewport captures and other table-preview states stay open. Migration remains `IMPLEMENTING`.

## GPUI PostgreSQL table preview filter/sort theme and viewport matrix — 2026-12-03

- Runtime source SHA: `44e941ea635c5beae253b035ce2487b9660b17bd`; source was unchanged at documentation baseline `2d7a5503a6f770a4d9ab08ff9f10820554001373`.
- A disposable PostgreSQL 18 fixture exposed `public.previewfilter` with `(1, alpha)`, `(2, beta)`, `(3, gamma)`. Runtime captures now cover Light and Dark at 1280×800, 1440×900 and 1920×1080.
- PASS: applying `label contains amm` returned only `gamma` (`Rows 1–1 of 1`) in all six theme/viewport combinations. Clear restored all three rows at 1280×800 Light. One sort click returned IDs `3, 2, 1` in all six combinations.
- Evidence: all filter and descending-sort screenshots are under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-postgres-table-preview-states/` as `pg-filter-amm-{light,dark}-{1280x800,1440x900,1920x1080}.png` and `pg-sort-desc-{light,dark}-{1280x800,1440x900,1920x1080}.png`; Clear evidence is `pg-filter-clear-light-1280x800.png`.
- No automated tests or builds were run; this was PostgreSQL provider runtime and visual verification. The disposable container, anonymous data volume and isolated app-data were removed.
- Limits: Oracle filter/sort theme and viewport captures, Oracle loading, other provider/state combinations and remaining database screens are open. Migration remains `IMPLEMENTING`.

## GPUI Oracle table preview loading and completion — 2026-12-03

- Runtime source SHA: `44e941ea635c5beae253b035ce2487b9660b17bd`; source was unchanged at documentation baseline `925f9e257112dad113bf1c1e17d89785a8751a69`.
- A disposable Oracle 26ai fixture served three rows from `DBPRO_META.SLOWPREVIEW`. A temporary row-level SELECT policy delayed the actual table read with `DBMS_SESSION.SLEEP(8)` so the GPUI `LoadTableData` request remained pending long enough to inspect.
- PASS: after `View rows`, GPUI Kit Spinner and loading copy were visible; Reload and pagination were disabled. After the Oracle request completed, the preview showed rows 1–3 of 3 (`alpha`, `beta`, `gamma`) and re-enabled Reload.
- Runtime evidence: Light at 1280×800: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-table-preview-states/oracle-loading-light-1280x800.png` and `oracle-loaded-after-pending-light-1280x800.png`.
- No automated tests or builds were run; this was Oracle provider runtime and visual verification only. The temporary Oracle container, policy, schema data and isolated app-data were removed.
- Limits: Oracle loading/completion was captured only in Light at 1280×800. Oracle filter/sort matrix and other provider/theme/viewport combinations remain open; migration remains `IMPLEMENTING`.

## GPUI Oracle table preview filter/sort theme and viewport matrix — 2026-12-03

- Runtime source SHA: `44e941ea635c5beae253b035ce2487b9660b17bd`; source was unchanged at documentation baseline `b520bf5d7d9086b19c371340cb6fc3100a9f07b2`.
- A disposable Oracle 26ai fixture exposed `DBPROMETA.PREVIEW_FIXTURE` with `(1, alpha)`, `(2, beta)`, `(3, gamma)`. Runtime screenshots cover Light and Dark at 1280×800, 1440×900 and 1920×1080.
- PASS: `LABEL contains amm` returned only `gamma` in all six theme/viewport combinations; Clear restored all three rows at 1280×800 Light. One ID sort click returned `3, 2, 1` in all six combinations.
- Evidence: the new Light/Dark 1440×900 and 1920×1080 captures plus Dark 1280×800 are under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-table-preview-states/` as `oracle-filter-amm-{light,dark}-{1440x900,1920x1080}.png`, `oracle-sort-desc-{light,dark}-{1440x900,1920x1080}.png`, `oracle-filter-amm-dark-1280x800.png` and `oracle-sort-desc-dark-1280x800.png`. Existing Light 1280×800 captures are `gpui-oracle-connection/table-filter-amm-fixed-1280x800-light.png`, `table-sort-id-1-1280x800-light.png` and `table-preview-after-filter-fix-1280x800-light.png`.
- No automated tests or builds were run; this was Oracle provider runtime and visual verification only. The disposable container and isolated app-data were removed.
- Limits: this closes the Oracle filter/sort matrix only. Other provider/state combinations and remaining database screens remain open; migration stays `IMPLEMENTING`.

## GPUI Oracle table preview scalar edit runtime — 2026-12-03

- Runtime source snapshot: `303c76738371c3072e42c607e3a272f66e7cf5b7`; `table_data_edit_actions.rs` source blob last changed at `f4215c48035e5fe3b11f81659ef079df953291a7`.
- A disposable Oracle 26ai fixture contained `DBPROMETA.EDIT_PREVIEW` with primary key `ID` and rows `(1, original)`, `(2, untouched)`. In GPUI, `LABEL` on row 1 was staged as `discarded` and discarded; a direct SQL read remained `(1, original)`. A second edit staged `applied`, used Apply changes, and refreshed the preview.
- PASS: a separate Oracle SQLPlus read after Apply returned `(1, applied)`, `(2, untouched)`. This exercises the GPUI `ApplyTableChanges` command through the runtime worker and table-data service to Oracle; Discard left persisted data unchanged.
- Runtime evidence: Light at 1280×800 under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-table-preview-states/`: `oracle-edit-discard-staged-light-1280x800.png`, `oracle-edit-discarded-light-1280x800.png`, `oracle-edit-apply-staged-light-1280x800.png`, `oracle-edit-applied-light-1280x800.png`.
- No automated tests or builds were run; this was Oracle provider runtime verification. The disposable container, table and isolated app-data were removed.
- Limits: only scalar `VARCHAR2` update/discard was verified through GPUI at Light 1280×800. Oracle insert/delete UI paths, conflict/unknown-outcome recovery, PostgreSQL GPUI edit runtime, binary edits for PostgreSQL/Oracle, and the remaining visual/state matrix stay open.

## GPUI PostgreSQL table preview scalar edit runtime — 2026-12-03

- Runtime source snapshot: `8f9cdc2d7cabf646184dcb5e6e58cf70e2e79603`; `table_data_edit_actions.rs` source blob last changed at `f4215c48035e5fe3b11f81659ef079df953291a7`.
- A disposable PostgreSQL 18 fixture contained `public.edit_preview` with primary key `id` and rows `(1, original)`, `(2, untouched)`. GPUI staged `discarded` for row 1 and discarded it; an independent `psql` query still returned `original`. GPUI then staged and applied `applied`; the preview refreshed.
- PASS: a separate `psql` query after Apply returned `(1, applied)`, `(2, untouched)`. The operation followed `ApplyTableChanges` through the runtime worker and table-data service to PostgreSQL; Discard did not mutate persisted data.
- Runtime evidence: Light at 1280×800 under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-postgres-table-preview-states/`: `pg-edit-discard-staged-light-1280x800.png`, `pg-edit-discarded-light-1280x800.png`, `pg-edit-apply-staged-light-1280x800.png`, `pg-edit-applied-light-1280x800.png`.
- No automated tests or builds were run; this was PostgreSQL provider runtime verification. The disposable container, anonymous data volume and isolated app-data were removed.
- Limits: only scalar `TEXT` update/discard was verified through GPUI at Light 1280×800. Unknown-outcome/conflict recovery, insert/delete UI paths, PostgreSQL/Oracle binary cells and the remaining visual/state matrix stay open.

## GPUI PostgreSQL table-edit conflict recovery — 2026-12-03

- Runtime source snapshot: `fb7e1b780cc4d65a2916728f779b1966e683d4e9`; relevant blobs: `table_data_preview.rs` `34f699987c815137ae9803ca9b1305b3d33b2db3`, `sql_builder/mutation.rs` `50760ed5771ec2e4ec33b0e50e0fead3191e3542`, PostgreSQL connector `4327fbc6431eaa8bbda72a1c2c40890dc34db8e4`.
- A disposable PostgreSQL 18 fixture started with `(1, original)`, `(2, untouched)`. After GPUI loaded the row and staged `staged2`, a separate `psql` connection wrote `external2`. Apply returned the conflict message, disabled Apply and retained the staged value; direct SQL still returned `(1, external2)`, `(2, untouched)`. Discard cleared the staged change, and Reload refreshed the preview to `external2`; a second direct read matched.
- PASS: conflict detection, rollback/preservation of the concurrent PostgreSQL update, and the instructed Discard → Reload recovery path were exercised through GPUI at Light 1280×800.
- Evidence: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-postgres-table-preview-states/pg-edit-conflict-{staged-light,light,discarded-light,reloaded-light}-1280x800.png`.
- No automated tests were run. `env -u RUSTUP_TOOLCHAIN cargo +stable check -p db-pro-gpui --locked` passed on Rust 1.100.1. The direct `cargo check` attempt was rejected because the shell forced Rust 1.96.1. The temporary fixture, isolated app-data, Xvfb app and anonymous database volume were removed after capture.
- Limits: conflict recovery was verified only on PostgreSQL 18 at Light 1280×800. Unknown-outcome recovery, insert/delete UI paths, binary edits and the broader theme/viewport matrix remain open; migration stays `IMPLEMENTING`.

## Compatible lockfile refresh — `xcursor` 0.3.12 — 2026-12-03

- `cargo update --dry-run --verbose` identified `xcursor` 0.3.11 → 0.3.12 as the only remaining compatible lockfile update. `cargo update -p xcursor` updated only that package; a follow-up dry run reported zero packages to update.
- `env -u RUSTUP_TOOLCHAIN cargo +stable check -p db-pro-gpui --locked` passed on Rust 1.100.1. `env -u RUSTUP_TOOLCHAIN LIBRARY_PATH=/tmp/db-pro-gpui-link-libs cargo +stable build -p db-pro-gpui --locked` passed using a temporary symlink to the host's installed `libxkbcommon-x11.so.0`; no machine package or configuration was changed. The vendor `crypto-common` emitted 17 existing `generic_array` deprecation warnings.
- Rust 1.100.1 is the stable point release listed by the [official Rust announcement](https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/). The broader manifest-constrained major dependency audit remains open.

## GPUI PostgreSQL query cancellation and destructive confirmation — 2026-12-03

- Runtime source snapshot: `a6fe32eb0979fde71a4d591aa167f61123ec0f0b`; `query_workbench/view.rs` blob `59d04fb66c755ff835ee4c3d990b06ad1e6111c6` (`render_run_action`, `render_destructive_confirmation`, Escape handler).
- A disposable PostgreSQL 18 fixture began with one row in `public.delete_guard`. GPUI showed the exact `DELETE FROM public.delete_guard;` before running it. Cancel returned to the editor and a direct `psql` count stayed at 1. Re-running and explicitly choosing Run destructive SQL showed one affected row; `psql` then returned count 0.
- PASS: `SELECT pg_sleep(20);` entered Running with `Cancel · Esc`; clicking Cancel changed the status to `Query cancelled`, incremented query history, and a direct `pg_stat_activity` check found no active matching statement.
- Evidence: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-postgres-query-safety/` contains Light 1280×800 captures for the destructive confirmation, cancelled confirmation, applied deletion, running query and cancelled query.
- No automated tests or builds were run for this runtime slice. The PostgreSQL 18 container, anonymous volume, isolated app-data and Xvfb session were removed.
- Limits: confirmation and cancellation were verified on PostgreSQL 18 at Light 1280×800 only. SQLite/Oracle provider parity, keyboard-only checks and broader theme/viewport coverage remain open; migration stays `IMPLEMENTING`.

## GPUI schema overview row action grouping — 2026-12-04

- Baseline HEAD: `35fc381b59d1bbe5921188ff6c2f51400ed2cc7c`. Exact changed source blob: `crates/gpui-app/src/query_workbench/schema_overview_view/table_card.rs` `a155fb3e5425c930b89f21f4194e837a30ffec37`, lines 51–74.
- Visual review of the existing SQLite overview showed `View rows` and `Diagram` distributed to opposite sides of each row. Grouped both actions at the row edge with GPUI Kit buttons and the existing `gap_2` spacing; table label, metadata, row order and actions are unchanged.
- SQLite runtime: a temporary four-table fixture loaded through GPUI, the overview showed all four tables, and `View rows` opened `main.customer`. The preview displayed `1 | Aster`; independent `sqlite3 -readonly` query returned `1|Aster`.
- Runtime screenshots: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-schema-overview-layout/` contains Light/Dark overview captures at 1280×800, 1440×900 and 1920×1080; it also contains Dark hover/pressed captures at 1920×1080 and the resulting SQLite row preview.
- `env -u RUSTUP_TOOLCHAIN cargo +stable check --locked -p db-pro-gpui`: PASS. Initial `env -u RUSTUP_TOOLCHAIN cargo +stable build --locked -p db-pro-gpui` failed at link time because the host lacks the unversioned `libxkbcommon-x11.so`; retrying with `LIBRARY_PATH=/tmp/db-pro-gpui-link-libs` and a temporary symlink to the installed `libxkbcommon-x11.so.0` passed. No machine configuration changed. The build emitted 17 existing `generic_array` deprecation warnings.
- `rustfmt +stable --edition 2021 --check crates/gpui-app/src/query_workbench/schema_overview_view/table_card.rs` and `git diff --check`: PASS. `cargo +stable fmt --package db-pro-gpui -- --check` reports existing import-order differences in other package files; the changed file was formatted and checked directly. No automated tests were run.
- Limits: only SQLite's successful row-preview route was runtime-verified here. PostgreSQL, Oracle, and overview empty/loading/error states remain open; migration stays `IMPLEMENTING` and egui/eframe cutover remains pending until the full migration gates pass.

## GPUI PostgreSQL schema overview and row preview — 2026-12-04

- Runtime source snapshot: HEAD `35fc381b59d1bbe5921188ff6c2f51400ed2cc7c`; schema-row source blob `a155fb3e5425c930b89f21f4194e837a30ffec37` (`table_card.rs:51-74`). No source changed during this runtime-only increment.
- PostgreSQL 18.7 ran in the existing Kiri fixture `dbpro-postgres-params`, host port 55432, database `gpui_params`. A unique temporary login and `public.gpui_overview_1c5891ac23` were created with a single row; the GPUI connection used a separate temporary `DB_PRO_DATA_DIR`.
- PASS: GPUI opened the PostgreSQL connection, loaded schema introspection, filtered the overview to the fixture table, and opened its `View rows` preview. The UI displayed `1 | PostgreSQL fixture`; a direct `psql` read returned `1|PostgreSQL fixture`.
- Runtime captures: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-schema-overview-layout/` contains PostgreSQL overview and row-preview captures in Light/Dark at 1280×800, 1440×900 and 1920×1080. The overview was filtered by the unique fixture suffix to keep the existing `gpui_kit_migration_fixture_20261203` table out of the preview route.
- Cleanup: the GPUI app was stopped, the temporary table and login were dropped, and a catalog check returned `false|false` for their presence. The existing Kiri container was left running.
- No automated tests, checks or builds were run in this runtime-only increment; the app binary used the source blob recorded above. Oracle and overview empty/loading/error matrices remain open; lifecycle remains `IMPLEMENTING`.

## GPUI Oracle schema context TTC piggyback parsing — 2026-12-04

- Baseline HEAD: `35fc381b59d1bbe5921188ff6c2f51400ed2cc7c`. Current source blobs: `vendor/oracle-rs/src/connection.rs` `1c596d322f5157d0040099bf9eff624c808cde84`; `vendor/oracle-rs/src/connection/server_piggyback.rs` `0ef8f89a801cc4a6d91bb7129e4d72e020eaaf8b`.
- Finding: Oracle 23 returned TTC message `ServerSidePiggyback` opcode `SYNC` after `ALTER SESSION SET CURRENT_SCHEMA`; the DML response parser treated its payload as new message types and failed with an invalid length indicator. Added a focused server-piggyback parser module and routed TTC type 23 to it. Known Oracle server opcodes are consumed with length checks; unknown opcodes fail explicitly.
- `env -u RUSTUP_TOOLCHAIN LIBRARY_PATH=/tmp/db-pro-linker-libs cargo +stable build --locked -p db-pro-gpui`: PASS. The link directory contains a temporary symlink to the installed `libxkbcommon-x11.so.0`; no system packages/configuration changed. Existing `generic_array` deprecation warnings remain.
- GPUI runtime on Oracle Free 23 (schema-parser source blob `68ff191d842dbc188df441b61136c0f95f128349`): connection and 53-table introspection completed; selecting `DBPRO_CUSTOM` succeeded; `SELECT id, label FROM shared_rows` displayed `1 | custom schema`; `SELECT * FROM secret_rows` displayed Oracle `ORA-00942` instead of a protocol parsing failure. Light 1280×800 captures: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-schema-selector/custom-schema-query-light-1280x800.png` and `restricted-query-error-light-1280x800.png`.
- After extracting the parser into the current source blobs, the direct provider runtime probe passed all three assertions: custom-schema row read, restricted-table `ORA-00942`, then reset to `DBPRO_META` and default-schema row read. Output: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-schema-selector/oracle-driver-runtime.txt`.
- `rustfmt +stable --edition 2021 --check vendor/oracle-rs/src/connection/server_piggyback.rs` and `git diff --check`: PASS. The same rustfmt check on the pre-existing monolithic `connection.rs` reports extensive unrelated formatting differences; it was not reformatted. No automated tests were added or run.
- Limits: UI restoration after a permission error and timeout was not captured; only the provider-level reset after permission denial passed on the current blobs. The full Oracle selector Light/Dark viewport matrix remains open; lifecycle stays `IMPLEMENTING`.

## Legacy ER viewport zoom/pan disposition — 2026-12-04

- Decision: keep importing legacy node positions, but do not carry the connection-wide legacy zoom/pan into the GPUI per-focus neighborhood. The old transform can frame a different set of nodes and put the focused neighborhood off-center; GPUI starts each focus at 100% with zero pan.
- Source evidence at HEAD `35fc381b59d1bbe5921188ff6c2f51400ed2cc7c`: `legacy_diagram_layout.rs` blob `e44219c519257e1bd972787d9c547a063d084e03` deserializes only positions (`:9-13`); `schema_diagram_view/persistence.rs` blob `430b69f020c9cba7f127dac4a127dad5ab9a79b7` resets zoom/pan on focus (`:7-12`).
- Reused runtime evidence: the isolated legacy-layout fixture imported node positions and per-focus GPUI positions took precedence; the ER neighborhood screenshots were inspected in Light/Dark at 1280×800, 1440×900 and 1920×1080 under `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-legacy-layout/`.
- This closes the explicit legacy viewport disposition item only. PostgreSQL/Oracle ER runtime, Windows/macOS import paths, and the remaining migration matrix stay open; lifecycle remains `IMPLEMENTING`. No source or runtime behavior changed in this documentation update.

## GPUI large SQLite schema: filtering and ER layout restore — 2026-12-04

- Source snapshot: HEAD `35fc381b59d1bbe5921188ff6c2f51400ed2cc7c`; working-tree blobs: `schema_overview_view/table_search.rs` `451ac605afc1851dfb733414adee77cf5a608ad4`, `schema_overview_view/table_card.rs` `a155fb3e5425c930b89f21f4194e837a30ffec37`, `schema_diagram_view.rs` `fcc0dda6dd557425d320cdcde8919e4ace8bcc97`, `schema_diagram_view/node_drag.rs` `509e8001f7ca15f8b71488fde1c2dddcb821b931`, and `schema_diagram_view/persistence.rs` `430b69f020c9cba7f127dac4a127dad5ab9a79b7`.
- Build: `env -u RUSTUP_TOOLCHAIN LIBRARY_PATH=/tmp/db-pro-linker-libs cargo +stable build --locked -p db-pro-gpui` PASS; 17 existing `generic_array` deprecation warnings. No automated tests were run.
- Fixture: isolated SQLite database with 256 tables (`table_000`–`table_255`) and 255 parent foreign keys. GPUI connected and introspected all 256 tables; the runtime log measured 15 ms between the introspection start/completion events in this run (single-run observation, not a performance claim).
- PASS: schema overview showed 256 tables. Filtering `table_255` showed `1 of 256`; opening Diagram focused `main.table_255` and rendered its FK to `main.table_254`.
- PASS: dragged the `table_255` node by 200×120 px. Metadata stored focus `main.table_255` with positions `table_255=(590.003, 144.002)` and `table_254=(20, 310)`. After stopping and restarting GPUI with the same isolated metadata directory, reopening the connection, filtering the same table and opening Diagram restored the layout. The dragged and reopened 1280×800 Light screenshots have identical SHA-256 `a83e53ee2c3f6b7bfb6061d8f67fc91c9a6ae1675c3e633989ef851802372117`.
- Runtime captures: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-er-large-schema/` (`schema-overview-1280x800-light.png`, `schema-filter-table-255-1280x800-light.png`, `diagram-table-255-dragged-1280x800-light.png`, `diagram-table-255-reopened-1280x800-light.png`).
- The app and Xvfb were stopped; the temporary connection, SQLite fixture, metadata directory and linker symlink directory were removed. This verifies SQLite at Light 1280×800 only. PostgreSQL/Oracle, Dark, 1440×900, 1920×1080 and the broader ER state matrix remain open; migration stays `IMPLEMENTING`.

## GPUI ER PostgreSQL 18.7 runtime — 2026-12-04

- Provider: Kiri container `dbpro-postgres-params`, database `gpui_params`, server version `18.7`. Exact source state during the provider run: HEAD `35fc381b59d1bbe5921188ff6c2f51400ed2cc7c`; `schema_diagram_view.rs` blob `fcc0dda6dd557425d320cdcde8919e4ace8bcc97`, `schema_diagram_view/layout.rs` `e94c32988c63beda7e30fd82f4a9366b727d767c`, `schema_diagram_view/edges.rs` `23cd9b39c9bdd58ee915635b1bc10dac171e4b61`, `schema_diagram_view/relations.rs` `5aa86de9ffdd91b620b8528fe965be04393ce088`, `schema_overview_view/table_card.rs` `a155fb3e5425c930b89f21f4194e837a30ffec37`, PostgreSQL introspection `e57101dd63889bec51b282760dcab295140acaa9`.
- Fixture: created a temporary role and schema with `parent` and `child` tables plus `child.parent_id → parent.id`. GPUI saved/opened the connection and runtime logs confirmed connection success and introspection of 3 total tables, including the pre-existing public fixture. The ER view showed one related table and the FK mapping from child to parent.
- Captures: `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-postgres-er/` contains the relationship view at Light and Dark, 1280×800, 1440×900 and 1920×1080. The provider run preceded the layout polish below; the final geometry/color/routing changes were verified separately on SQLite.
- Cleanup: stopped GPUI/Xvfb, dropped only the generated schema and role, verified both catalog entries absent, and removed the isolated appdata/credentials. The existing public fixture and Kiri container were preserved. Connection creation through the Test connection button is not claimed; the verified path was Save then Open.
- Limits: PostgreSQL ER behavior is verified; Oracle GPUI ER runtime is pending. No automated tests were run in this provider slice.

## GPUI ER layout, contrast and moved-edge routing — 2026-12-04

- Source snapshot: HEAD `35fc381b59d1bbe5921188ff6c2f51400ed2cc7c`; final working-tree blobs: `schema_diagram_view.rs` `774d24b2deb03a181b6ea5a9a3a948ec2ace7176`, `schema_diagram_view/layout.rs` `46a15579c253fb6e7a7555f9bd6db1c0a5a01d8a`, `schema_diagram_view/edges.rs` `8d663d06b9e4ef2bdc1f36acb90b343ae9347189`.
- Change: center node bounds inside the canvas and center the canvas when the viewport has spare width; use the GPUI Kit theme link token and a 2 px stroke for FK edges; pick horizontal or vertical edge anchors from the relative node positions so moved edges keep a visible, correctly directed arrow.
- Runtime fixture: isolated SQLite `parent`/`child` schema. Final-source Light and Dark diagrams were visually inspected at 1280×800, 1440×900 and 1920×1080. Then dragged the focused node 96×80 px on Dark 1920×1080, restarted GPUI, and confirmed the layout restored and the arrow remained visible at the correct target. Captures are in `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-er-layout/`, including `diagram-child-1920x1080-dark-dragged.png` and `diagram-child-1920x1080-dark-reopened-routed.png`.
- Validation: `LIBRARY_PATH=/tmp/db-pro-linker-libs cargo +stable build --locked -p db-pro-gpui` PASS with 17 existing `generic_array` deprecation warnings; targeted stable rustfmt check on the 3 changed Rust files PASS; `git diff --check` PASS. Workspace `cargo +stable fmt --all -- --check` FAILED on formatting differences across multiple workspace files; those unrelated files were not reformatted. No automated tests were added or run.
- Limits: this visual pass used SQLite; PostgreSQL provider evidence is recorded above. Oracle ER runtime, ER loading/error/empty states and the 256-table Dark/wide viewport matrix remain open. Lifecycle stays `IMPLEMENTING`.

## GPUI ER Oracle Free 23 runtime — 2026-12-04

- Source snapshot: HEAD `35fc381b59d1bbe5921188ff6c2f51400ed2cc7c`; working-tree blobs: `crates/infrastructure/src/oracle/connector.rs` `fc339d496249d2b51d606d7e1c86026ba067ab67`, `crates/infrastructure/src/oracle/schema.rs` `44d915cee11debe8a27c83858dddac7ad6e83563`, `crates/infrastructure/src/oracle/schema_foreign_keys.rs` `d6dfd5c3309a93ab0ae4f0f12cff71a6b867eb8b`, `vendor/oracle-rs/src/connection.rs` `1c596d322f5157d0040099bf9eff624c808cde84`, `vendor/oracle-rs/src/connection/server_piggyback.rs` `0ef8f89a801cc4a6d91bb7129e4d72e020eaaf8b`, `schema_diagram_view.rs` `774d24b2deb03a181b6ea5a9a3a948ec2ace7176`, `schema_diagram_view/layout.rs` `46a15579c253fb6e7a7555f9bd6db1c0a5a01d8a`, `schema_diagram_view/edges.rs` `8d663d06b9e4ef2bdc1f36acb90b343ae9347189`, `schema_overview_view/table_card.rs` `a155fb3e5425c930b89f21f4194e837a30ffec37`.
- Provider fixture: temporary Oracle Free container, server version `23.0.0.0.0`; owner `GPUI_ER_FC9F795D` had `PARENT` and `CHILD` with one reference constraint `CHILD.PARENT_ID → PARENT.ID`. The GPUI saved-connection Open flow completed and introspection logged 53 tables; Schema Overview showed the two fixture tables and Diagram showed the same FK direction and target `PARENT.ID`.
- Captures: Light 1280×800, 1440×900 and 1920×1080 in `/home/vietis/.agents/outputs/db-pro/artifacts/gpui-oracle-er/` (`diagram-child-1280x800-light.png`, `diagram-child-1440x900-light.png`, `diagram-child-1920x1080-light.png`). Captures were visually inspected; nodes and directed connector remain legible at each size.
- Validation: `LIBRARY_PATH=/tmp/db-pro-linker-libs cargo +stable build --locked -p db-pro-gpui` PASS before the provider run, with 17 existing `generic_array` deprecation warnings; targeted stable rustfmt on the three ER source files PASS; `git diff --check` PASS. Workspace `cargo +stable fmt --all -- --check` had failed on existing formatting drift in multiple workspace files. No automated tests were run.
- Cleanup: stopped and removed the temporary Oracle container and its isolated appdata/credential directory. The existing `dbpro-postgres-params` container remained running and unchanged.
- Limits: Oracle connection/introspection/FK direction are verified on the final GPUI source. Oracle Dark captures, ER loading/error/empty states, and the full three-provider theme/viewport matrix remain open. The overall lifecycle remains `IMPLEMENTING`.

## Dependency refresh and GPUI preview row deletion — 2026-12-04

- Toolchain/releases: local `rustc +stable --version` is `1.100.1`; the [official Rust release post](https://blog.rust-lang.org/2026/11/27/Rust-1.100.1/) identifies 1.100.1 as the current stable release. `crates/gpui-app/Cargo.toml` remains on `gpui-kit 0.12.0`, the latest release listed by [GPUI Kit](https://gpui-kit.com/releases/).
- Dependency refresh: `cargo +stable update --dry-run --verbose` reported five compatible lockfile updates: `async-task 4.7.1 → 4.8.0`, `lucide-icons 1.86.0 → 1.87.0`, `os_pipe 1.2.3 → 1.2.4`, `polling 3.11.0 → 3.12.0`, and `rustls 0.23.47 → 0.23.48`. `cargo +stable update` applied them. `Cargo.lock` blob: `9922980d040cad3f06101f3ca3efcfa27b25f9b8`.
- Dependency validation: `cargo +stable check --workspace --locked` passed in 38.52s after the lock refresh, with 17 existing `generic_array` deprecation warnings. This ran before the GPUI row-delete edits below and does not compile-verify them. The direct-manifest audit for newer major releases remains open.
- Source snapshot: HEAD `bba40e6879871316a6859388748ab9923a43f2fb`; current blobs: `crates/gpui-app/src/query_workbench/table_data_edit.rs` `dafe897536516614dce8007520c77431e8694bec`, `table_data_edit/deletion.rs` `1cddbb8dadb1ce725d816443a84f8c0cd6f837e6`, `table_data_edit_actions.rs` `58d63f8481fec2285021f6aa822faa3a311f74ee`, `table_data_edit_view.rs` `3f0bf796fdad1b7345aa3b901cc341d784b253e2`, `table_data_edit_view/actions.rs` `23f4c87720b3b502453b4de6753762fdfc7c4a6b`, and `table_data_preview.rs` `e20481ebaaf517e73ee23b3f03579cb5948e6763`.
- Mutation path: `runtime_schema_types.rs` `80e0e57911a65d3aa7b0b1e05f483ccf2197a007`, `ui-adapter/src/translate/translate_cmd.rs` `c9b5f6192e12c15b788eec31794de4c82a92e0b4`, `runtime/src/worker.rs` `2566dcbb190b386958401bc093909ba74bf12393`, `core/src/application/table_data_service.rs` `4370f103eabc09f79862d84efbd8a5de6b72517f`, and `core/src/application/table_mutation_execution.rs` `85d48db6e643da0e4c6c63568d7fbf11f3e1da07` are unchanged from the checked workspace source.
- Code change: GPUI can stage/undo a delete for the selected row using its complete primary key and type metadata. It rejects deleting a row with staged cell edits, requires a separate explicit confirmation before dispatch, and reloads a valid page offset if the result count shrinks. The existing runtime translates and applies `UiTableMutation::Delete` through the table-change transaction service.
- Validation/limits: no build, automated test or runtime verification was run after these UI edits, per the user's instruction to avoid builds. Insert-row UI, delete runtime evidence, and the remaining table-preview provider/theme/state matrix are still open.

## GPUI table preview insert staging and Oracle column metadata — 2026-12-04

- Source snapshot: HEAD `7350692b267449cbe1f257b941139da3bf40fd88`; working-tree blobs: Oracle `schema.rs` `74d85e47c256b1513d8f718a407b5137afe5a54a`; GPUI `table_data_edit.rs` `4bcd6cd5181ab9c5c28c8d547ca35d19447f8e31`, `table_data_edit/insertion.rs` `0fadf57c676c31bb74cc50807f1680832dc23323`, `table_data_edit_actions.rs` `6adcdbff3c4134d625090c419663c7b78ce3fafc`, `table_data_edit_actions/insertion.rs` `f5cf0e22bc68e1261d7a858a70356aa18901a134`, `table_data_edit_view.rs` `90ea84bbe9e7bd4e1c36fda2cb2ca34232f7cc62`, `table_data_edit_view/insertion.rs` `34bd9fa4db18035550063eace69966cb24044a0a`, `table_data_preview.rs` `bc640c2c9f64d44185d77efd26a17d18e5b96350`, and `lifecycle.rs` `57d8a555365491176c69f98905325ecbc3eae18c`.
- Change: Oracle introspection now returns `DATA_DEFAULT`, `IDENTITY_COLUMN` and `VIRTUAL_COLUMN`. GPUI table preview can open a separate row form, choose Value/NULL/Default per column, stage multiple inserts, and submit through the existing `UiTableMutation::Insert` and `ApplyTableChanges` path. Dirty-state guards preserve an open form when switching or closing previews.
- Existing-path source anchors: protocol `runtime_schema_types.rs` `80e0e57911a65d3aa7b0b1e05f483ccf2197a007`, UI translator `translate_cmd.rs` `c9b5f6192e12c15b788eec31794de4c82a92e0b4`, runtime worker `worker.rs` `2566dcbb190b386958401bc093909ba74bf12393`, table service `table_data_service.rs` `4370f103eabc09f79862d84efbd8a5de6b72517f`, mutation execution `table_mutation_execution.rs` `85d48db6e643da0e4c6c63568d7fbf11f3e1da07`; SQL builder `mutation.rs` `50760ed5771ec2e4ec33b0e50e0fead3191e3542` rejects an empty insert column list.
- Validation: targeted `rustfmt --edition 2021 --config skip_children=true` passed for the changed Rust sources; `git diff --check` passed for tracked changes and the new Rust files had no trailing whitespace. No build, test or runtime command was run, per the user's instruction to avoid machine load. The earlier workspace check predates this slice and does not verify it.
- Limits: compile and provider/runtime behavior remain unverified for this slice. Default-only inserts still require at least one explicit Value or NULL because the existing SQL builder rejects an empty insert column list. Oracle catalog behavior and compatibility with older Oracle versions were not rechecked against a live provider.
- Status: GPUI migration remains `IMPLEMENTING`; the table-preview checklist row stays open until compile and PostgreSQL/SQLite/Oracle runtime and visual gates pass.

## GPUI table preview control decomposition — 2026-12-04

- Source snapshot: HEAD `678a5c2312ae0aaa7dd890bb3124d761ef54ee8d`; working-tree blobs: `table_data_edit_view.rs` `f7feab615703354c90680c15979217c8e3e6ea36`, `table_data_edit_view/insertion.rs` `b785a967d2a568bc492859edd92c655c5a0742ad`, new `table_data_edit_view/row_controls.rs` `e3a3ad2771de73ad1bfbaf687b989478795cc9a6`, `table_data_edit_view/staged_changes.rs` `9682ff67ccfb0b9460e7492792f7bbbd66a8df64`, and `table_data_edit_view/status.rs` `21ead5cef5a10ac7ca8a7b3964ed8651849ad9d6`.
- Change: `render_controls` now composes focused renderers for row actions, insert controls, staged changes and status messages. Existing action order, permission gates and messages are preserved; no visual behavior change is claimed.
- Validation: targeted Rust formatting and `git diff --check` passed. No build, test or runtime launch was performed per the user's instruction.
- Limits: this is source-only refactoring; compile and rendered UI remain unverified. The table-preview and full GPUI migration acceptance rows stay open.

## GPUI admin panels, agent, explain, DDL and schema sidebar — 2026-12-04

Source: `7c83d9fd`, `0729f169` and the follow-up commit containing this entry. Linux, Xvfb; `cargo build --locked -p db-pro-gpui` passed. No `cargo test`, clippy or workspace check was run.

- SQLite (isolated data dir): connection create/open/delete; query and query error; destructive confirmation; schema sidebar filter/select/reload; Explain; table DDL opens a new tab; Monitoring local state and ANALYZE; Agent panel unconfigured state.
- PostgreSQL 18.7 (fixture `dbpro-postgres-params`, temporary non-superuser login and database, both dropped afterwards): connect; schema list; query error; Explain; Monitoring snapshot; Security role list and RLS inspection with one policy; Server settings load; Objects FDW empty state. Light and Dark at 1280×800.
- Pending: any admin mutation on PostgreSQL (role/privilege changes, backend cancel/terminate, VACUUM, settings SET/RESET, FDW/replication/event-trigger actions); Replication and Event trigger tabs; backup/restore and its close blocker; live Agent run and API key save; CSV export save dialog (did not open under Xvfb); Oracle/MySQL/SQL Server for the new surfaces; 1440×900 and 1920×1080 for the new surfaces.
- Known gaps: sidebar lists no views or functions; Test connection while editing does not reuse the stored password (same as egui).

## GPUI visual query builder and settings — 2026-12-04

`cargo build --locked -p db-pro-gpui` passed with no `gpui-app` warnings; no tests or clippy. SQLite in Xvfb at 1280×800: builder adds a FROM source, generated SQL opens a new editor tab and runs; startup default connection is saved and opens after restart. Stored theme is applied at startup (`DB_PRO_GPUI_THEME` overrides it), so a store without saved settings now starts dark, as egui does.

Pending: builder JOIN/column/filter/order controls and PostgreSQL; theme persistence across restart without the override; rows-per-page effect on a table larger than one page.

## GPUI command palette — 2026-12-04

`cargo build --locked -p db-pro-gpui` passed. SQLite in Xvfb at 1280×800 Light: Ctrl+K opens, filtering and Enter switch section, Escape closes. Connection, new-tab and theme entries, Dark mode and the macOS ⌘ key were not exercised.

## GPUI files/git, RLS mutations and audit export — 2026-12-04

`cargo build --locked -p db-pro-gpui` passed without `gpui-app` warnings; no tests or clippy. PostgreSQL 18.7 temporary database (dropped afterwards): Enable RLS showed the quoted SQL, required acknowledgement, applied, and `pg_class.relrowsecurity` became true; Disable RLS preview shown pinned above the panel and not applied. Files section: empty state only.

Pending: everything behind the native folder/save dialogs (file tree, search, create/delete, git stage/commit, audit export), which did not open under Xvfb; RLS force/no-force and policy create/alter/drop.

## GPUI explorer views, routines and triggers — 2026-12-04

`cargo build` and `cargo test -p db-pro-gpui` passed; the package has 0 tests. SQLite in Xvfb: a view and a trigger are listed, opening the view shows its definition in a new tab; Ctrl+K inside the SQL editor leaves the text unchanged. Routines (PostgreSQL) were not exercised.

## GPUI Agent query document and SQL patch — 2026-12-04

`cargo build --locked -p db-pro-gpui` passed. The Agent panel now snapshots the active query tab and can apply an approved patch to it. Runtime check is limited to opening the Agent section; no provider key was available, so submit, patch preview, apply and revert are NOT verified.

## GPUI schema compare and data tools — 2026-12-04

- `cargo build --locked -p db-pro-gpui`: passed, no warnings. `cargo test --locked -p db-pro-gpui`: 12 passed (run before the input-label change). Later at the follow-up commit: 13 tests passed and `cargo clippy --locked -p db-pro-gpui --all-targets -- -D warnings` passed.
- Defect found before wiring: both INSERT builders wrapped the script in `BEGIN`/`COMMIT`, which `execute_multi` refuses. GPUI now omits them; the runtime wraps the batch. CSV export now applies `guard_csv_field`.
- Runtime, SQLite at 1280x800 light: CSV import wrote 2 rows (quote preserved); synthetic seed wrote 100 rows; "Build INSERT SQL" opened a query tab; schema compare reported an added table and column and produced a migration preview.
- Not verified: PostgreSQL, keyed table data diff, query export save dialog, migration handoff to editor, dark mode, other sizes.
- Mid-batch failure verified: a CSV import whose second row duplicated a primary key showed the error, and the first row was rolled back (`count(*)` = 0).

## GPUI masked query export — 2026-12-04

- `clippy -p db-pro-gpui --all-targets -D warnings` passed; 16 tests passed.
- SQLite runtime: Partial mask on detected `email`, NULL preserved. Redact and Hash only covered by unit test or not at all (Hash not exercised in the app); file save not verified.
- The key is `masking.key` in the runtime data directory. On macOS and Windows that directory name differs from the egui one, so hashes differ between the two apps there.

## GPUI table copy and header layout — 2026-12-04

- `clippy -p db-pro-gpui --all-targets -D warnings` passed; 16 tests passed.
- The adapter is ported from `native-app/src/table_copy_port.rs`; no protocol change.
- SQLite to SQLite: a missing target column failed with "RolledBack" and wrote nothing; after adding it, "Skip existing" kept the conflicting row and wrote the other three.
- Not verified: PostgreSQL, Abort and Replace policies, several tables at once, a production target.
- Header: with two connections open the Connections button was clipped at 1280px; section tabs now sit on their own row.

## GPUI export preview cost — 2026-12-04

- The export preview now lays out the first 200 lines; the saved file keeps every row.
- Measured on the debug build under Xvfb, 5000-row export on screen, 60 wheel steps, process CPU time: before 2.88 s and 2.89 s; after 2.01 s and 2.10 s. No release-build or frame-time measurement.

## GPUI CSV file load — 2026-12-04

- clippy clean; unit tests cover the size limit, non-UTF-8 input and byte-order mark. The button renders. The native file dialog was NOT verified (it does not open under Xvfb).

## GPUI compare layout and format — 2026-12-04

- The crate is now formatted with `cargo +nightly fmt -p db-pro-gpui` (earlier commits used a 2024-edition rustfmt that disagrees with the repository config). `--check` is clean; clippy and 18 tests passed after formatting.
- The "Table" field in row comparison was squeezed to a few characters; fields now have a fixed width.
- Keyed row diff verified between two SQLite files: 1 changed, 3 equal, matching the data.
- Screenshots with two connections open: Data at 1920x1080 dark, Compare at 1440x900 light and 1280x800 dark. Other surfaces were not recaptured at these sizes after the header change.

## GPUI data tools on PostgreSQL 18 — 2026-12-04

Temporary non-superuser role and database, removed afterwards.

- Synthetic seed wrote 100 rows (boolean, date, numeric columns).
- Copy SQLite → PostgreSQL: "Abort on conflict" reported the key and wrote nothing; "Replace existing" wrote four rows with NULL preserved, and reset a target-only column (see FINDINGS, P1). The confirmation card now warns about this; Cancel verified.
- Hash masking on `email`; a `numeric(20,4)` value exported without precision loss.
- Schema compare reported an added view, an added column and a removed column.
- Not verified on PostgreSQL: CSV import, keyed row diff, migration handoff.

## Remaining runtime commands — 2026-12-04

Compared the `UiCommand` variants sent by `crates/app`+`crates/ui` with those sent by `crates/gpui-app`. File pickers differ by design (GPUI uses `rfd`).

- SSH private key: Browse button shown with the tunnel enabled. The native dialog itself did not open under Xvfb.
- Routine debug check: SQLite reports "Not supported". PostgreSQL not verified.
- SQL suggestion: explicit button with the egress note; with no provider it reports "AI provider is not configured". A real suggestion and Insert are not verified (no API key). egui's automatic Subtle/Eager ghost-text modes are not ported; the context sent has no table aliases, CTE names or foreign-key neighbours.
- `db-pro-gpui`: clippy `-D warnings` clean, 21 tests passed.

A matching command list does not prove feature parity: UI behaviour that sends no command is not covered by this comparison.

- Closing a connection is now refused while a monitoring action, a server setting change or a table copy into it is in flight (source and tests checked; not reproduced in the running app).
- Event comparison: GPUI does not handle `OperationProgress` (status text only) or `QueryQueued` (no emitter found in runtime or adapter).

## PostgreSQL 18 parameters and transactions — 2026-12-04

Temporary non-superuser role and database, removed afterwards.

- Found and fixed: `$1::text` also listed a bogus `:text` parameter (`core` scanner read `::` casts as named binds; egui uses the same scanner). `db-pro-core` `sql_parameters` test and clippy passed.
- Empty string binds as `''` (`isnull = false`, `len = 0`); an untouched field refuses to run; an invalid integer shows the server error.
- `begin` + insert stayed invisible to another session; `rollback` left no row; `commit` persisted it; no idle-in-transaction session remained. Killing the app with an open transaction left no row.
- Closing the connection with an open transaction was refused. The toolbar now says "Transaction open".
- Not verified: Oracle and MySQL for the same paths.

## Query result sorting — 2026-12-04

SQLite, 1280×800 Light: clicking the integer column ordered 11,10,2,1 then 1,2,10,11. Clippy clean, 22 tests passed. PostgreSQL types and large results not measured.

## 2026-12-04: saved tasks (first slice) and narrow-window toolbar

- `cargo clippy -p db-pro-gpui --all-targets -D warnings`, `test` (25 passed) and `build`: passed.
- Runtime, SQLite, Xvfb, with `XDG_DATA_HOME` pointing at a seeded fake egui `app.ron`: legacy task imported with its schedule fields kept; backup task shown with Run disabled; read task ran; write task asked for confirmation first; failing SQL recorded as Failed; delete asked for confirmation; tasks and history survived a restart.
- At 1000x700 the Run button was clipped; the saved-query name field now shrinks and Run is fully visible.
- Follow-up: a task run is refused while a query tab holds a transaction (same guard as the editor; read-only is enforced by the connector). Verified with `begin`. A ~22 s recursive CTE showed "Running…" with Delete disabled, and Close connection was refused.
- Not verified: PostgreSQL task runs, a real user's egui store.

## 2026-12-04: task notifications

SQLite, 1280x800 Light: running a task and switching to Query showed a success toast. Clippy clean, 25 tests passed. Failure toast not captured.

## 2026-12-04: line and area result charts

SQLite, 1280x800 Light: Type button cycles Bar, Line, Area; straight segments. Clippy clean, 25 tests passed.

## 2026-12-04: query shortcuts

SQLite, 1280x800 Light: F5 ran, Ctrl+Shift+F formatted, Ctrl+S saved the named query, Ctrl+N opened the connection form. Clippy clean, 25 tests passed. macOS modifier not run.

## 2026-12-04: export, backup and maintenance task runs

Clippy (-D warnings), 25 tests and build of db-pro-gpui passed. Runtime: only the task list for the three kinds was seen (SQLite); none of the three was run.

## GPUI workspace header — 2026-12-12

Source SHA: `e137e6302a8e298fc6a6beb28b700131d2807855`. Removed the always-visible connection tab dropdown, clarified the Connections action and search label, and separated notification title, filters, and actions. The Errors filter now has its own empty message in all five locales.

`cargo +1.100.1 test -p db-pro-gpui --bin db-pro-gpui -q`: 188 passed. `cargo +1.100.1 build -p db-pro-gpui -q`: passed. Targeted rustfmt and `git diff --check`: passed. GPUI captures were inspected in Light/Dark at 1280×800 and wider requested sizes, plus 960×700; notification populated, empty, and Errors-filter states were inspected at 1280×800. Files: `/tmp/dbpro_gpui_header_{light,dark}_{1280,1440,1920}.png`, `/tmp/dbpro_gpui_header_dark_960.png`, `/tmp/dbpro_gpui_notifications_{light,dark}_1280.png`, `/tmp/dbpro_gpui_notifications_{empty,errors}_{light,dark}_1280.png`. macOS capped requested 1920×1080 capture at 1440×870 logical points. Hover and keyboard focus were not visually captured.
