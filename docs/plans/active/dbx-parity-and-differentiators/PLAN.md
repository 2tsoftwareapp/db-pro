# Plan — DBX parity và sáu differentiator

## Trạng thái

`IMPLEMENTING`

- Tiến độ: `table-copy-integrity` đã có typed/composite core, app tests và live typed-copy/rollback evidence riêng trên PostgreSQL, SQLite, MySQL, SQL Server; MySQL còn có metadata-lock runtime proof. Native transfer visual evidence đã có 24 PNG exact-size cho form/running/error/success trong `evidence/transfers/manifest.json`; workspace check/clippy/test/release hiện PASS, còn fmt/cc-scan chỉ báo lỗi kế thừa ngoài slice. `source-review` đã hoàn tất deterministic unified/split diff, stale-base handling, syntax spans SQL/Rust/JSON/YAML, synchronized scroll/hunk navigation, empty/stale states và Agent patch confirmation dùng chung viewer (64 diff tests, 11 split-widget tests, 5 pointer tests, 32 Agent tests); runtime evidence Light/Dark ở 1280×800, 1440×900, 1920×1080 đã được lưu kèm manifest; split-review manifest verify 33 artifact/15 source-content hash và Agent patch manifest verify 29 artifact/8 source-content hash, cùng binary capture SHA-256 `82e6da4998ec25a5f3e77a8a2f0c6ef4e2c8bd8b4a922c22730da6b04f37c683`. SEC-01 plain/custom restore có lexical validation/private spool/`\restrict`, strict patched-tool gates (`psql` 17.11+/18.6+/19+, `pg_restore` 17.12+/18.7+/19+), real PostgreSQL/psql 17.12 evidence, real custom-archive round-trip PostgreSQL/`pg_restore` 17.12, default 8 GiB input limit, immediate cross-platform plain-spool unlink và private custom-restore spool chống source-path TOCTOU. SQLite cũng enforce input limit trước validation. Independent re-review trả ACCEPT WITH P2; regression wiring-order đã PASS; workspace tests 2588 passed / 0 failed / 88 ignored và Clippy PASS. SEC-01 vẫn chưa đóng vì evidence chưa gắn candidate SHA, chưa có runtime 18.7/19/crafted-archive exploit proof, còn crash-safe pgpass/custom-spool cleanup và Windows spool runtime proof. SEC-02 đã có provisional implementation: confirmation destructive/mutation mang SHA-256 request hash gắn exact serialized tool input (SQL không trim), connection/schema/document version và runtime fail-closed khi hash không khớp, kèm real SQLite proof (wrong hash không drop bảng, exact hash mới drop). Destructive approval UX đã được hardening thành centered modal với friendly target identity, exact SQL, acknowledgement gate, cross-tab guard, waiting state và composer blocking; chưa đóng canonical vì cần independent review và PostgreSQL destructive proof.

- Baseline DB Pro: `fcc8f3605e4d0cf173d660bc79707ef683fae0ca`
- Branch: `main` (owner override 2026-09-30; không worktree)
- DBX audit SHA: `2ee4168b4f1928f3e9db34a3c524d1a6d4ed41e8`
- Capability map: [`CAPABILITY_MAP.md`](../../../../CAPABILITY_MAP.md)
- Working tree: giữ nguyên toàn bộ thay đổi có trước; không reset/clean/stash/commit hàng loạt

## 1. Mục tiêu

Xây DB Pro thành database/agent IDE đạt parity năng lực với `t8y2/dbx` và vượt qua ở sáu differentiator đã chốt:

1. Native GPU rendering Metal/DX12/Vulkan/WebGPU và text vector-outline trên GPU.
2. Terminal Ghostty-VT tích hợp, terminal tabs và thao tác code trong app.
3. Code review với syntax highlighting, split diff và xem thay đổi trực tiếp.
4. Generative UI an toàn cùng flowchart và sequence diagram vector.
5. Plugin Luau hot-reload không biên dịch lại Rust.
6. Browser delivery bằng WASM/WebGPU.

Track A không bị thay thế bởi sáu differentiator. Provider breadth, data workflows, CLI/MCP, backup/restore, SSH, browser gateway và web shell đều nằm trong completion audit.

## 2. Bằng chứng nền

### DB Pro tại baseline

- Native provider đang có: PostgreSQL, SQLite, MySQL, SQL Server — `crates/infrastructure/src/lib.rs:1-10`, `crates/app/src/connection/config.rs:30-49`.
- Connector contract và capability registry đã tồn tại — `crates/core/src/ports/db_connector.rs:63`, `crates/core/src/domain/capabilities.rs:139-199`, `crates/infrastructure/src/connector.rs:154`.
- Nhiều engine khác chỉ là card “coming soon”, chưa có runtime variant — `crates/app/src/connection/config.rs:36-48`.
- Native UI dùng `eframe`/`egui`; `glow` đang bật, `wgpu` chưa bật — `crates/ui/Cargo.toml:9`.
- SQL renderer dùng `LayoutJob`/`Galley`, không phải glyph outline GPU — `crates/ui/src/editor/renderer.rs:1925-1956`.
- Diff hiện có là unified, mới xuất hiện ở gallery — `crates/ui/src/components/diff/ui.rs:20-31`, `crates/app/src/component_gallery/component_gallery_surfaces.rs:277-296`.
- Patch preview chỉ in original/proposed dạng text — `crates/app/src/agent/agent_thread_surface_view.rs:264-290`.
- Terminal hiện có là static output; workspace chạy shell một lần với stdin null — `crates/ui/src/components/dev_tools/ui.rs:18-23`, `crates/app/src/files/ide_workspace_scan.rs:331-350`.
- Extension registry hiện lưu manifest/metadata, chưa có executable handler hoặc enforcement — `crates/core/src/domain/extension.rs:13-57`, `crates/core/src/application/extension_loader.rs:40-101`.
- Chưa có release WASM/browser path — `.github/workflows/release.yml:1-20`.
- Có nền ER diagram và viewport tái sử dụng — `crates/ui/src/diagram/model.rs:23-100`; plan `er-diagram-canvas-ux` đang active, phải phối hợp.

### DBX tại audit SHA

- Frontend Vue/Vite trong Tauri; không có application WASM build — `src-tauri/tauri.conf.json:6-10`, `src-tauri/Cargo.toml:11-13`.
- Có split diff primitive nhưng không có syntax tokenization/review workflow — `apps/desktop/src/components/common/SideBySideTextDiff.vue:41-143`.
- Generative rich content là chart + sandboxed HTML, không phải general UI runtime — `apps/desktop/src/lib/ai/richContent/aiRichContent.ts:2-91`, `apps/desktop/src/components/ai/rich/AiHtmlPreview.vue:80-137`.
- Plugin chạy native sidecar/iframe; hot reload là build/watch, không phải Luau runtime — `crates/dbx-plugin-runtime/src/plugins/runtime.rs:1254-1279`, `plugins/sdk/dev-host/runtime.mjs:109-147`.
- Browser backend là Axum phục vụ SPA, chưa phải WASM client — `crates/dbx-web/src/main.rs:315-404`.
- DBX tuyên bố 100+ databases; claim này chưa được runtime chứng minh trong audit — `README.md:228-230`.

## 3. Phạm vi

### Track A — parity thực tế

- Hợp đồng provider, capability gating, typed values, cancellation, conformance và fixture matrix.
- Hoàn thiện MySQL và SQL Server; bổ sung Redis, MongoDB, DuckDB, ClickHouse, Oracle, Elasticsearch.
- Oracle dùng `oracle-rs` 0.1.7 cho async/Tokio, EZConnect, TLS hệ thống và bind values. Slice đầu có connect/test/query, DDL qua SQL editor và table/column/primary-key introspection trong current schema; các CRUD/schema mutations, cross-schema discovery, indexes/FKs, transactions, cancellation, backup và read-only connection vẫn capability-gated cho tới khi có adapter/runtime proof.
- JDBC bridge cho breadth bên ngoài native connector, chỉ sau trust/process gate.
- Schema diff/migrate, data compare/sync, import preview, export, dump/restore, scheduled tasks.
- CLI chính thức dùng chung service/safety layer.
- MCP server expose typed tools, confirmation, audit, cancel và least privilege.
- Browser gateway và web shell.

### Track B — differentiators

- `graphics-backends`, `vector-text`.
- `terminal-workbench`.
- `source-review`.
- `vector-diagrams`, `generative-ui`.
- `luau-plugin-runtime`.
- `web-shell`.

## 4. Không làm

- Không khôi phục frontend React/Vite/Tauri-webview đã archive.
- Không clone pixel-for-pixel DBX; parity là capability/runtime, không phải giao diện.
- Không thay static `TerminalBlock` bằng terminal emulation giả.
- Không gọi `stdin(Stdio::null())` là PTY tương tác.
- Không gọi SQL highlighter là general code-review highlighter.
- Không gọi unified diff là split diff.
- Không gọi ER diagram là flowchart/sequence diagram.
- Không gọi extension metadata là executable plugin runtime.
- Không coi WGPU bật là đã có vector-outline text.
- Không gửi raw native credential/keyring/PTY sang browser.
- Không claim “100+ databases”, “hot reload an toàn”, “WebGPU pass” hoặc bất kỳ gate nào nếu chưa có bằng chứng tương ứng.
- Không sửa baseline working tree ngoài slice đang thực hiện.

## 5. Kiến trúc và quyết định

### 5.1 Provider

- Giữ `DbConnector` làm contract; mỗi engine là adapter, không branch provider trong UI.
- Capability phải trả lời supported/partial/unsupported kèm reason; unsupported operation không phát SQL.
- Native connector ưu tiên driver typed; JDBC bridge là process-isolated compatibility lane, không phải lối đi cho raw SQL không kiểm soát.
- DB→DB copy phải giữ typed `CellValue`/`QueryParam`, yêu cầu conflict key tường minh (hỗ trợ composite key), reject null/duplicate key và giữ toàn bộ target write set atomic.
- Mọi provider có conformance test chung và live fixture riêng. PostgreSQL/SQLite/MySQL/SQL Server không suy ra hành vi của nhau.

### 5.2 Host capability broker

- Một policy path cho permission, confirmation, audit, credential reference, timeout/cancel và resource limit.
- CLI, MCP, browser, JDBC, plugin và agent tool đều gọi broker; không tự kiểm tra bảo mật song song.
- Secret chỉ tồn tại ở native credential store hoặc broker; log/audit redaction bắt buộc.

### 5.3 Graphics

- Giữ `glow` làm fallback ổn định; thêm `wgpu` phía sau feature/build contract.
- Backend selection và diagnostics ở application/runtime layer, không hard-code theo OS.
- `vector-text` là pipeline riêng: font source → shaping → glyph outline → GPU cache → render; fallback về egui text khi thiếu capability.
- Không thay font atlas của egui rồi gọi đó là vector text.

### 5.4 Terminal

- Ghostty-VT là core parser/terminal model; host Rust sở hữu PTY, process lifecycle, input/output, resize, tabs, clipboard và bridge.
- Pin đúng `vt-X.Y.Z`, Zig toolchain, checksum/provenance và supported platform artifacts.
- Command không nối shell string từ input không tin cậy; mọi terminal process có cancel/kill, output bound và trust policy.

### 5.5 Source review

- Diff model tách khỏi UI; hỗ trợ context/add/remove, line mapping, hunk boundaries và stale patch base.
- Split view đồng bộ scroll, giữ line number/marker riêng, dùng syntax token spans thay vì tô cả dòng.
- SQL dùng highlighter hiện có khi phù hợp; ngôn ngữ khác qua parser/tokenizer có test.
- Patch preview tích hợp vào agent confirmation; không tự apply khi base đã thay đổi.

### 5.6 Diagram và generative UI

- Flowchart/sequence có IR riêng, deterministic layout và accessibility metadata.
- AI chỉ trả JSON IR đã validate; không trả HTML/script/Luau tùy ý.
- Bound node/edge/text/image/layout depth/size; canonical native components render IR.
- Generative UI dùng chung diagram/canvas primitives và host capability broker.

### 5.7 Luau plugin

- Runtime sandbox không cho `os`, `io`, package loader hoặc network/filesystem trực tiếp.
- Host API typed, permission-checked và versioned; side effect qua broker.
- CPU interrupt, memory limit, output/response bound và timeout là bắt buộc.
- Untrusted plugin chạy process/VM isolation riêng; hot reload prepare → validate → swap → health check → rollback.
- Provenance/signature/trust policy phải đạt trước khi bật package ngoài.

### 5.8 Browser

- WASM client là native-egui web target, không phải React archived.
- Browser chỉ nói chuyện `browser-gateway`; gateway giữ credential, thực thi safety/confirmation/audit và stream result.
- WebGPU được ưu tiên khi có; WebGL fallback phải hoạt động.
- Native-only capabilities (keyring, PTY, direct SQLite file, OS menu, clipboard quyền) phải có capability matrix và lý do rõ ràng.

## 6. Acceptance criteria tổng

### Track A

- [ ] Provider matrix đầy đủ cho PostgreSQL, SQLite, MySQL, SQL Server, Redis, MongoDB, DuckDB, ClickHouse, Oracle, Elasticsearch và JDBC bridge.
- [ ] Oracle: connection/query/schema/DDL/capability scope hoàn tất; unsupported được gate; live fixture chứng minh hết các thao tác đã quảng bá.
- [ ] Mỗi provider có connection/test/query/cancel/introspection/mutation/export tương ứng capability; unsupported bị gate rõ ràng.
- [ ] Data workflows chạy end-to-end trên ít nhất PostgreSQL và SQLite; capability khác được ghi riêng supported/partial/pending.
- [ ] DB→DB copy giữ typed values, null/binary/decimal/temporal semantics; conflict dùng key tường minh và composite key, không dùng cột đầu tiên.
- [ ] CLI chạy connect/test/query/export/schema với cùng safety policy như UI.
- [ ] MCP server expose typed tools, confirmation, audit, cancellation và credential redaction.
- [ ] SSH, backup/restore và scheduled tasks không bị regression; plan active liên quan được đóng hoặc chuyển evidence.
- [ ] Browser gateway có authn/authz, session expiry, request bound, query policy, destructive confirmation, audit và cancellation.
- [ ] Claim provider breadth có live/runtime evidence; README/STATUS không ghi claim vượt bằng chứng.

### GPU/text

- [ ] Metal, DX12, Vulkan và WebGPU được chọn/kiểm tra trên platform tương ứng; fallback và lý do không khả dụng hiển thị rõ.
- [ ] Text vector-outline render trực tiếp trên GPU, không qua egui font atlas trên đường vector.
- [ ] Zoom/pan/motion giữ độ sắc nét; đo frame time, cache memory, glyph coverage và artifact size trước/sau.

### Terminal

- [ ] Ghostty-VT được pin, build có provenance và chạy trên native target đã support.
- [ ] Terminal tabs, interactive input/output, resize, copy/paste, shell exit/reconnect, cancel/kill và output bound hoạt động.
- [ ] Có regression cho control sequence, Unicode, large output, resize và process failure.

### Code review

- [x] Syntax highlighting cho SQL và ít nhất Rust/JSON/YAML; token spans không phá diff geometry.
- [x] Split diff với synchronized scroll, line mapping, hunk navigation và normal/empty/stale states.
- [x] Agent patch preview dùng split diff và stale-version handling; apply/reject đi qua confirmation hiện có.

### Generative UI/diagram

- [ ] Flowchart và sequence diagram có IR, deterministic layout/routing, pan/zoom/minimap và vector export.
- [ ] AI output bị validate/allowlist/bound; không có script, arbitrary HTML, path hoặc network access.
- [ ] Generative surface render bằng canonical native component và có audit/provenance.

### Luau

- [ ] Plugin Luau chạy được mà không compile Rust, với typed/versioned host API.
- [ ] Permission, CPU/memory/output limit, timeout, trust/provenance và rollback có test.
- [ ] Hot reload không để lại active state hỏng; failed reload rollback nguyên trạng.
- [ ] Untrusted package không được enable trước sandbox/trust gate.

### Browser

- [ ] `wasm32-unknown-unknown` build/package chạy được.
- [ ] WebGPU và WebGL fallback đều có browser runtime evidence.
- [ ] Browser không nhận raw native credential/PTY/keyring; gateway enforce confirmation/audit/cancel.
- [ ] Console/network, auth/session expiry, reconnect, normal/loading/error/empty states được kiểm tra.

## 7. Thứ tự thực hiện

### Wave 0 — risk spikes/contracts

1. Track A source/capability audit và reconciliation với active plans.
2. `source-review` model + split diff contract.
3. Ghostty-VT build/provenance spike.
4. WGPU dual-renderer spike.
5. Luau sandbox/limit spike.
6. WASM/gateway threat-model spike.

### Wave 1 — vertical slices độc lập

1. `table-copy-integrity` (P1: typed values + explicit conflict key).
2. `source-review` hoàn chỉnh.
3. `terminal-workbench` core.
4. `vector-diagrams`.
5. `host-capability-broker`.
6. `provider-contract` hardening; hoàn thiện MySQL/SQL Server.
7. `data-workflows` parity.

### Wave 2 — nền tảng và automation

1. `graphics-backends` → `vector-text`.
2. `luau-plugin-runtime` sau sandbox gate.
3. `generative-ui` sau `vector-diagrams`.
4. Provider connectors mới.
5. `cli-workbench`, `mcp-server`, `provider-jdbc-bridge`.

### Wave 3 — browser

1. `browser-gateway`.
2. `web-shell` + WebGPU/WebGL fallback.
3. Full provider/native/browser completion audit.

## 8. Verification contract

### Lệnh bắt buộc khi chạm Rust

```bash
.agents/scripts/search-memory.sh "subsystem hoặc exact error"
cargo +nightly fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release --locked -p db-pro-native
bash scripts/check-ui-architecture.sh
bash .skills/clean-code/scripts/clean-code-scan.sh rust --diff --ratchet --ci
python3 tools/cc-scan.py . --fail-on error
```

### Provider/runtime

```bash
# Cụ thể từng fixture; không suy ra provider khác
cargo test -p db-pro-infrastructure --test pg_integration -- --ignored
cargo test -p db-pro-infrastructure --test mysql_integration -- --ignored
cargo test -p db-pro-infrastructure --test sqlserver_integration -- --ignored
cargo test -p db-pro-infrastructure --test sqlite_integration -- --ignored
```

Tên test target và env thực tế phải được xác minh trước khi chạy; target không tồn tại hoặc fixture thiếu phải ghi `SKIPPED/BLOCKED`, không ghi pass.

### Native UI

```bash
DB_PRO_CAPTURE_TO=/tmp/db-pro-capture.png \
DB_PRO_WINDOW_SIZE=1280x800 \
./target/debug/db-pro-native
```

Lặp cho Light/Dark, 1280×800, 1440×900, 1920×1080 và normal/loading/error/empty. Ảnh phải được đọc/inspect, không chỉ tồn tại.

### Browser/graphics/terminal/plugin

Mỗi module phải định nghĩa test/runtime command riêng trong `CHECKLIST.md` và ghi kết quả vào `VERIFICATION.md`; source inspection không bao giờ được ghi là runtime evidence.

## 9. Completion gates

- [ ] PLAN/CHECKLIST/FINDINGS/VERIFICATION phản ánh đúng việc đã làm.
- [ ] P0=0, P1=0; mọi finding được resolve/reject/downgrade có bằng chứng.
- [ ] Regression tests chứng minh invariant quan trọng.
- [ ] PostgreSQL và SQLite được tính riêng; mọi provider khác có matrix riêng.
- [ ] Unsupported operation được capability-gate và có reason.
- [ ] Native UI feature đi hết `UiCommand → runtime worker → backend service → database → introspection → UiEvent → refreshed UI`.
- [ ] Web feature có browser runtime evidence riêng.
- [ ] STATUS.md khớp state và plan folder.
- [ ] Không acceptance row nào bị bỏ khi chuyển plan sang completed.

## 10. Known limitations tại thời điểm plan

- Chưa chạy build/test/runtime nào cho initiative này.
- Working tree đang dirty bởi feature-cluster review fixes; kết quả tương lai phải tách baseline failure khỏi regression của slice.
- Host có thể giới hạn framebuffer 838px theo evidence cũ; phải ghi đúng kích thước thực tế.
- Một số provider/runtime target chưa có fixture trên host; đó là `BLOCKED`, không phải pass.
- Các dependency lớn (Ghostty, WGPU, mlua, JDBC, gateway auth) chưa được thêm; mỗi thay đổi dependency phải qua spike, license/provenance review và focused build.
