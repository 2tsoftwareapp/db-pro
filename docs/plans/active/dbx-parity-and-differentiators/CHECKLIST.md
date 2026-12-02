# Checklist — DBX parity và sáu differentiator

Baseline: `fcc8f3605e4d0cf173d660bc79707ef683fae0ca`  
Capability map: [`CAPABILITY_MAP.md`](../../../../CAPABILITY_MAP.md)  
Plan: [`PLAN.md`](PLAN.md)

Quy ước: mỗi task có acceptance, verification, dependency và phạm vi file. Task `S` = 1–2 file, `M` = 3–5 file. Không task nào được đánh dấu xong nếu thiếu automated/runtime evidence bắt buộc.

## Wave 0 — audit, contract và risk spike

### W0-01 Provider architecture audit
- Acceptance: chốt contract/factory/capability/cancellation/introspection seams cho bốn provider hiện có và extension points cho provider mới.
- Verify: đọc source tại baseline, đối chiếu active plans MySQL/SQL Server/SSH/provider SQL; ghi file:line trong `FINDINGS.md`.
- Dependencies: none.
- Files: `FINDINGS.md`.
- Scope: M.

### W0-02 Data và automation surface audit
- Acceptance: phân loại schema diff, data diff/sync, table copy, import/export, dump/restore, SSH, CLI, MCP, gateway và web delivery.
- Verify: agent audit + đọc trực tiếp đường P1 table copy; ghi evidence trong `FINDINGS.md`.
- Dependencies: none.
- Files: `FINDINGS.md`.
- Scope: S.
- Status: [x] audit hoàn tất; P1 table copy đã được xác minh trực tiếp.

### W0-03 Security/credential threat model
- Acceptance: threat model cho CLI/MCP/web/JDBC/plugin/AI; chốt confirmation, audit, secret custody, resource limit và trust owner.
- Verify: security review; mọi P0/P1 có mitigation/test trước implementation.
- Dependencies: W0-01, W0-02.
- Files: `docs/architecture/*`, `FINDINGS.md`.
- Scope: M.
- Status: [ ] partial — threat model và SEC-01…SEC-11 đã ghi evidence. SEC-01 có strict plain/custom tool gates, real psql 17.12 evidence, real custom-archive round-trip PostgreSQL/`pg_restore` 17.12, default 8 GiB restore-input limit, immediate cross-platform plain-spool unlink, private custom-restore spool chống source-path TOCTOU và independent ACCEPT WITH P2; regression preflight-order đã PASS. SEC-02 có post-review hardening commit `9dd43b54` với independent ACCEPT WITH P2; trước đó có provisional dirty-tree implementation: exact request hash binding + runtime `ConfirmationMismatch` fail-closed, real SQLite executor proof, và P1 UX hardening với centered destructive approval modal (friendly target, exact SQL, acknowledgement, cross-tab guard, waiting/composer state) cùng 12 deterministic visual captures (normal + cross-tab); chưa canonical vì cần independent review và PostgreSQL destructive proof. Canonical SHA evidence, crash-safe pgpass/custom-spool cleanup, Windows spool runtime proof, runtime 18.7/19, crafted-archive exploit proof và các SEC rows còn lại vẫn mở.

### W0-04 Source-review contract
- Acceptance: diff model, token span, hunk/stale-base contract và component API được chốt.
- Verify: unit tests cho line mapping/hunk/stale base trước UI.
- Dependencies: none.
- Files: `crates/ui/src/components/diff/*`, tests.
- Scope: M.
- Status: [x] hoàn tất — deterministic unified/split model, stale-base rejection, SQL/Rust/JSON/YAML token spans, synchronized shared viewport và hunk navigation; 64 diff tests + 11 split-widget tests PASS.

### W0-05 Ghostty-VT spike
- Acceptance: pin `vt-X.Y.Z`, Zig version, C ABI, checksum/provenance, native artifacts và PTY host contract.
- Verify: build/run spike trên macOS arm64; ghi binary size, unsupported targets và license.
- Dependencies: W0-03.
- Files: spike crate/docs only; không đổi production path.
- Scope: M.

### W0-06 WGPU dual-renderer spike
- Acceptance: `glow` + `wgpu` compile, backend selection/diagnostics và fallback contract.
- Verify: focused native build; capture/adapter info trên host; không claim vector text.
- Dependencies: none.
- Files: `crates/ui/Cargo.toml`, renderer bootstrap, tests/docs.
- Scope: M.

### W0-07 Luau sandbox spike
- Acceptance: VM sandbox, host API prototype, CPU interrupt/memory/output limit và failed-reload rollback.
- Verify: malicious/timeout/memory probes; process isolation decision được ghi.
- Dependencies: W0-03.
- Files: spike crate/docs only.
- Scope: M.

### W0-08 WASM/gateway spike
- Acceptance: `wasm32-unknown-unknown` compile, transport contract, browser capability matrix và credential boundary.
- Verify: browser smoke tối thiểu; console/network và unsupported native capability được ghi.
- Dependencies: W0-03.
- Files: web spike crate/docs.
- Scope: M.

## Wave 1 — P1 integrity và vertical slices độc lập

### W1-01 `table-copy-integrity`: typed core
- Acceptance:
  - [x] `CellValue` được bind thành `QueryParam` cùng kiểu; NULL/BYTES/DECIMAL/JSON/temporal không còn bị ép `Text`.
  - [x] Conflict key phải tường minh, nằm trong selected columns; composite key dùng AND predicates; null/duplicate source key bị reject.
  - [x] Replace delete có `max_affected_rows = 1`; toàn bộ statements vẫn một target transaction.
  - [x] Conflict uniqueness/equality dùng semantics/collation của database; mọi target table đi qua atomic-target validation trước source read.
- Verify:
  - [x] Viết test fail trước cho typed/null/binary/composite/stale-key.
  - [x] `cargo test -p db-pro-core table_copy`
  - [x] `cargo test -p db-pro-core`
- Dependencies: W0-02.
- Files: `crates/core/src/application/table_copy.rs`, `crates/core/src/application/tests/table_copy_tests.rs`, connector port/adapters.
- Scope: M.
- Status: [x] core contract hoàn tất; provider runtime được tính riêng ở W1-03.

### W1-02 `table-copy-integrity`: UI contract
- Acceptance:
  - [x] UI có conflict-key input, validate key nằm trong columns và không suy diễn cột đầu tiên.
  - [x] Request truyền key columns; empty key không chạy copy.
  - [x] Error/running/success states không làm mất form state (unit evidence + deterministic native visual evidence; không claim interactive UAT).
- Verify:
  - [x] `cargo test -p db-pro-app chosen_copy`
  - [x] Native capture Light/Dark 1280×800 cho form + running/error/success; bổ sung 1440×900 và 1920×1080 theo UI evidence gate.
- Dependencies: W1-01.
- Files: `crates/app/src/tools/transfer_state.rs`, `transfer_activity_surface_view.rs`, `transfer_harness_view.rs`, `tests/transfer_harness_view_tests.rs`, capture fixture nếu cần.
- Scope: M.
- Status: [x] hoàn tất theo verification row — form/request unit tests PASS; 24 deterministic native captures (4 states × Light/Dark × 3 viewport) đã lưu trong `evidence/transfers/manifest.json`. Interactive UAT thật không được claim.

### W1-03 `table-copy-integrity`: provider evidence
- Acceptance:
  - [x] PostgreSQL và SQLite chứng minh typed/null/binary/composite copy và rollback.
  - [x] MySQL/SQL Server ghi supported/partial/blocked độc lập, không suy ra từ PG/SQLite.
- Verify: integration tests với fixture thật; ghi exact command/count/env redacted.
- Dependencies: W1-01, W1-02.
- Files: provider integration tests, `VERIFICATION.md`.
- Scope: M.
- Status: [x] hoàn tất — SQLite 2/2, PostgreSQL 2/2, MySQL 3/3 + metadata-lock 1/1, SQL Server 2/2; xem `VERIFICATION.md`.

### W1-04 `source-review`: diff model/hunks
- Acceptance:
  - [x] Line mapping, hunk boundaries, context/add/remove, stale base và deterministic output.
- Verify:
  - [x] Unit tests trước viewer; `cargo test -p db-pro-ui diff` **64 PASS**.
- Dependencies: W0-04.
- Files: diff handler/model/tests.
- Scope: M.
- Status: [x] hoàn tất — deterministic unified/split models, context/hunks, line mappings, exact-line preservation và stale-base rejection.

### W1-05 `source-review`: syntax spans
- Acceptance:
  - [x] SQL/Rust/JSON/YAML tokenization; invalid input không panic; spans giữ nguyên text.
  - [x] Unified và split viewers render token spans mà không đổi monospace geometry.
- Verify:
  - [x] Golden tests per dialect; 64 diff tests PASS.
- Dependencies: W1-04.
- Files: syntax/highlighter module/tests, dependency manifest nếu cần.
- Scope: M.
- Status: [x] hoàn tất — SQL dùng lexer hiện có; Rust/JSON/YAML là lightweight review highlighters, không claim full parser.

### W1-06 `source-review`: split viewer
- Acceptance:
  - [x] Side-by-side synchronized scroll, line gutters/markers và hunk navigation.
  - [x] Normal/empty/stale states; small diff dùng content height; scrolled parent không clip rows.
  - [x] Light/Dark runtime evidence ở 1280×800, 1440×900, 1920×1080.
- Verify:
  - [x] 11 split-widget tests PASS; 5 pointer-injection tests PASS.
  - [x] 30 PNG + interaction sheets/raw metrics/manifest tại `evidence/source-review/`; binary capture cuối `82e6da…`, 33 artifact và 15 source hash verified.
- Dependencies: W1-04, W1-05.
- Files: `components/diff/*`, tests.
- Scope: M.
- Status: [x] hoàn tất — shared horizontal/vertical viewport, hunk previous/next, exact content allocation và zero row spacing; xem `VERIFICATION.md` §6.

### W1-07 `source-review`: agent patch integration
- Acceptance:
  - [x] Patch preview dùng shared split diff với explicit SQL language.
  - [x] Stale version/range không apply; confirm/reject giữ nguyên policy.
  - [x] Empty patch hiển thị empty state; Apply Change/Reject vẫn hoạt động.
- Verify:
  - [x] 2 patch-preview frame tests PASS; `cargo test -p db-pro-app agent_` **32 PASS**.
  - [x] 24 PNG + contact/interaction sheets/metrics/manifest tại `evidence/agent-patch-confirmation/`; matrix recapture từ cùng binary capture cuối với split-review `82e6da…`, 29 artifact và 8 source hash verified.
- Dependencies: W1-06.
- Files: agent thread surface/tests, gallery/capture fixture.
- Scope: M.
- Status: [x] hoàn tất — Apply/Reject actions không đổi; stale guard nằm ở `agent_patch`/`agent_confirmation`; xem `VERIFICATION.md` §6.2.

### W1-08 `terminal-workbench`: VT core
- Acceptance: Ghostty-VT pinned; screen/scrollback/control sequence/Unicode model deterministic.
- Verify: VT fixtures và fuzz/property tests.
- Dependencies: W0-05.
- Files: terminal core module/tests, FFI bindings.
- Scope: M.

### W1-09 `terminal-workbench`: PTY host
- Acceptance: open/write/read/resize/exit/kill; output bound; no shell-string injection.
- Verify: real PTY integration trên macOS/Linux; failure/cancel tests.
- Dependencies: W1-08.
- Files: host/process module/tests.
- Scope: M.

### W1-10 `terminal-workbench`: tabs/UI
- Acceptance: terminal tabs, focus, copy/paste, reconnect, loading/error/empty states.
- Verify: UI tests + native captures/input smoke.
- Dependencies: W1-09.
- Files: app terminal surface/components/tests.
- Scope: M.

### W1-11 `vector-diagrams`: IR/layout
- Acceptance: flowchart/sequence IR, deterministic node/edge layout, validation và bounds.
- Verify: golden/property tests.
- Dependencies: none.
- Files: diagram module/model/layout/tests.
- Scope: M.

### W1-12 `vector-diagrams`: renderer/export
- Acceptance: pan/zoom/minimap, edge routing, accessibility metadata, SVG/vector export.
- Verify: geometry tests + native captures.
- Dependencies: W1-11.
- Files: view/exporter/tests.
- Scope: M.

### W1-13 `host-capability-broker`: policy core
- Acceptance: permission/confirmation/audit/credential-reference/limit contract; deny-by-default.
- Verify: policy unit tests + security review.
- Dependencies: W0-03.
- Files: core broker/policy/tests.
- Scope: M.

### W1-14 `provider-contract`: conformance
- Acceptance: shared conformance cho query/cancel/typed values/introspection/transaction; capability reason khớp code path.
- Verify: suite chạy cho PG/SQLite/MySQL/SQL Server với fixture riêng.
- Dependencies: W0-01.
- Files: conformance harness/tests.
- Scope: M.

### W1-15 `provider-mysql`: completion
- Acceptance: đóng transaction/introspection/backup/SSH capability gaps; unsupported không phát SQL.
- Verify: live MySQL suite + native UI evidence.
- Dependencies: W1-14.
- Files: mysql adapter/capabilities/tests.
- Scope: M.

### W1-16 `provider-sqlserver`: completion
- Acceptance: đóng transaction/explain/introspection capability gaps; native UI evidence.
- Verify: live SQL Server suite + native captures.
- Dependencies: W1-14.
- Files: sqlserver adapter/capabilities/tests.
- Scope: M.

### W1-17 `data-workflows`: schema diff parity
- Acceptance: so sánh defaults/nullability/constraints/triggers/routines; two-active-connection UI; migration preview/apply an toàn.
- Verify: PG/SQLite fixture + UI end-to-end.
- Dependencies: W1-14.
- Files: schema diff compare/state/view/tests.
- Scope: M.

### W1-18 `data-workflows`: sync/apply
- Acceptance: reviewed transactional sync apply, stale/conflict handling, affected-row guard; không còn preview-only.
- Verify: failure-injection + PG/SQLite runtime.
- Dependencies: W1-17.
- Files: data diff service/runtime/app/tests.
- Scope: M.

### W1-19 `data-workflows`: real import
- Acceptance: CSV file picker/preview/mapping/typed parameterized transactional import.
- Verify: malformed/Unicode/null/large file tests + PG/SQLite runtime.
- Dependencies: W1-14.
- Files: delimited transfer/app/tests.
- Scope: M.

### W1-20 `data-workflows`: Excel/Parquet
- Acceptance: XLSX reader + Parquet/Arrow adapters, bounded preview và typed writes.
- Verify: fixture tests + provider runtime.
- Dependencies: W1-19.
- Files: transfer adapters/tests/manifests.
- Scope: M.

### W1-21 `data-workflows`: dump/restore hardening
- Acceptance: cancellation, provider capability matrix, no-overwrite/partial-restore honesty; MySQL/SQL Server support hoặc explicit gate.
- Verify: live PG/SQLite và provider-specific tests.
- Dependencies: W1-14, W1-15, W1-16.
- Files: backup service/engines/tests.
- Scope: M.
- Status: [ ] partial — SEC-01 plain/custom PostgreSQL restore có lexical/private-spool/restricted-mode defense, strict patched-version gates, default 8 GiB input limit và real psql/`pg_restore`/PG 17.12 evidence; SQLite cũng enforce input limit. Independent re-review đã PASS với P2; canonical SHA, crash-safe pgpass/custom-spool cleanup, Windows spool runtime, 18.7/19 và crafted-archive exploit proof còn mở.

## Wave 2 — graphics, AI/plugin, provider breadth, CLI/MCP

### W2-01 `graphics-backends`: WGPU build/select
- Acceptance: feature-gated WGPU, Metal/DX12/Vulkan/WebGPU selection, diagnostics và Glow fallback.
- Verify: platform builds + adapter/fallback tests.
- Dependencies: W0-06.
- Files: manifests/bootstrap/tests.
- Scope: M.

### W2-02 `graphics-backends`: runtime evidence
- Acceptance: frame time, DPI, resize, device-loss/fallback và artifact size được đo.
- Verify: benchmark/capture script; ghi raw output.
- Dependencies: W2-01.
- Files: perf evidence/docs.
- Scope: S.

### W2-03 `vector-text`: shaping/outlines
- Acceptance: font source → shaping → glyph outline; không qua egui font atlas.
- Verify: glyph coverage/shaping tests và screenshots zoom/motion.
- Dependencies: W2-01.
- Files: vector text module/tests.
- Scope: M.

### W2-04 `vector-text`: GPU cache/render
- Acceptance: cache eviction, subpixel/DPI, fallback, memory/frame budget.
- Verify: benchmark + native captures.
- Dependencies: W2-03.
- Files: renderer/cache/tests.
- Scope: M.

### W2-05 `luau-plugin-runtime`: VM/host API
- Acceptance: Luau load/run, typed versioned API, deny `os/io/package/network`, permission broker.
- Verify: capability tests + malicious scripts.
- Dependencies: W0-07, W1-13.
- Files: runtime crate/host API/tests.
- Scope: M.

### W2-06 `luau-plugin-runtime`: limits/provenance
- Acceptance: CPU/memory/output/time limit, trust/signature/provenance, process isolation cho untrusted.
- Verify: runaway/oom/large-output/untrusted package tests.
- Dependencies: W2-05.
- Files: limits/trust/process/tests.
- Scope: M.

### W2-07 `luau-plugin-runtime`: hot reload/rollback
- Acceptance: prepare/validate/swap/health/rollback; failed reload giữ active state.
- Verify: reload success/failure/state corruption tests.
- Dependencies: W2-06.
- Files: lifecycle/UI bridge/tests.
- Scope: M.

### W2-08 `generative-ui`: IR/validator
- Acceptance: allowlisted components, bounded nodes/text/layout, provenance; no HTML/script/path/network.
- Verify: schema/fuzz/size-limit tests.
- Dependencies: W1-11, W1-13.
- Files: AI IR/validator/tests.
- Scope: M.

### W2-09 `generative-ui`: native renderer
- Acceptance: canonical components render IR; flowchart/sequence integrate; audit visible.
- Verify: UI tests + native runtime captures.
- Dependencies: W2-08, W1-12.
- Files: renderer/view/tests.
- Scope: M.

### W2-10 `provider-redis`
- Acceptance: connection/scan/get/set/ttl/cancel/capability/safety; no SQL assumption.
- Verify: live Redis fixture + conformance.
- Dependencies: W1-14.
- Files: adapter/factory/UI driver/tests.
- Scope: M.

### W2-11 `provider-mongodb`
- Acceptance: document query/mutation, collection introspection, BSON typed boundary, safety.
- Verify: live MongoDB fixture.
- Dependencies: W1-14.
- Files: adapter/factory/UI/tests.
- Scope: M.

### W2-12 `provider-duckdb`
- Acceptance: embedded/file query, typed analytics values, import/export/cancel.
- Verify: live DuckDB fixture.
- Dependencies: W1-14.
- Files: adapter/factory/UI/tests.
- Scope: M.

### W2-13 `provider-clickhouse`
- Acceptance: transport/auth/query/introspection/typed values/cancel/capability.
- Verify: live ClickHouse fixture.
- Dependencies: W1-14.
- Files: adapter/factory/UI/tests.
- Scope: M.

### W2-14 `provider-oracle`
- [x] W2-14a — Chọn `oracle-rs` 0.1.7: async/Tokio, TLS hệ thống, EZConnect, MIT OR Apache-2.0; chấp nhận giới hạn pre-1.0 và chưa có runtime cancellation.
- [x] W2-14b — Adapter/factory có connect/test/disconnect, connection/query timeout; password đi theo secret argument và không log. Cancel được khai báo unsupported và capability-gated.
- [ ] W2-14c — Mở rộng kiểm chứng typed result: live fixture đã xác nhận NUMBER, VARCHAR2, bind và casing Oracle; DATE/TIMESTAMP/LOB cùng các kiểu chưa map vẫn cần kiểm thử trước khi bật rộng.
- [ ] W2-14d — Đã introspect current-schema tables/columns/primary keys và chạy DDL qua SQL editor; views/indexes/FKs, schema mutation và transaction/rollback proof còn thiếu.
- [x] W2-14e — Oracle card/form được bật; query path dùng capability map và các structured operation chưa được xác nhận trả lý do Unsupported.
- [ ] W2-14f — Automated contract/adapter tests và live Oracle fixture cho connect, query/binds, introspection, DDL capability boundary, error/timeout/cancel và cleanup; ghi version server/driver cùng evidence.
  - Live Oracle fixture hiện pass connect/test, `SELECT :1 FROM DUAL`, CREATE/INSERT/SELECT/DROP và current-schema table/column/PK introspection; còn thiếu timeout/cancel/error matrix và server-version manifest.
- Dependencies: W1-14 (provider contract/capability matrix).
- Files dự kiến: Oracle adapter/provider factory, connection config/UI, capability mapping, tests/fixture manifests, Cargo manifests.
- Scope: M; chia tuần tự theo a→f để quyết định dependency trước implementation.

### W2-15 `provider-elasticsearch`
- Acceptance: index/search/mapping/mutation safety/cancel; no SQL assumption.
- Verify: live Elasticsearch/OpenSearch fixture.
- Dependencies: W1-14.
- Files: adapter/factory/UI/tests.
- Scope: M.

### W2-16 `cli-workbench`
- Acceptance: connect/test/query/export/schema JSON output; same broker/safety as UI.
- Verify: CLI integration with temp fixture; no secret in output.
- Dependencies: W1-13, W1-14.
- Files: CLI crate/manifest/tests.
- Scope: M.

### W2-17 `mcp-server`
- Acceptance: read-only trước, typed tools, confirmation, audit, cancel, credential redaction.
- Verify: MCP contract tests + destructive confirmation tests.
- Dependencies: W1-13, W1-14.
- Files: MCP crate/manifest/tests.
- Scope: M.

### W2-18 `provider-jdbc-bridge`
- Acceptance: driver allowlist, process-isolated RPC, schema/query typed result, timeout/cancel/provenance.
- Verify: live allowlisted JDBC fixture + malicious driver/path tests.
- Dependencies: W1-13, W1-14.
- Files: bridge crate/process/tests.
- Scope: M.

## Wave 3 — browser gateway và web shell

### W3-01 `browser-gateway`: auth/session
- Acceptance: authn/authz, session expiry/revoke, request bound, credential custody, audit redaction.
- Verify: integration/security tests; no raw credential to client.
- Dependencies: W0-08, W1-13.
- Files: gateway auth/session/tests.
- Scope: M.

### W3-02 `browser-gateway`: query/stream/cancel
- Acceptance: backend-enforced query policy, destructive confirmation, result streaming, cancel/reconnect.
- Verify: PG/SQLite runtime through gateway + failure injection.
- Dependencies: W3-01, W1-14.
- Files: routes/services/tests.
- Scope: M.

### W3-03 `web-shell`: WASM build/transport
- Acceptance: `wasm32-unknown-unknown` package, HTTP/WS adapter, persistence/menu/clipboard capability matrix.
- Verify: `cargo build --target wasm32-unknown-unknown`; browser load.
- Dependencies: W3-01, W0-08.
- Files: web crate/assets/tests.
- Scope: M.

### W3-04 `web-shell`: WebGPU/WebGL
- Acceptance: WebGPU preferred, WebGL fallback, diagnostics; native-only capability reasons.
- Verify: browser runtime evidence for both paths.
- Dependencies: W3-03, W2-01.
- Files: web renderer/bootstrap/tests.
- Scope: M.

### W3-05 Browser full matrix
- Acceptance: Light/Dark, 1280/1440/1920, normal/loading/error/empty, auth expiry, reconnect, confirmation/cancel.
- Verify: browser automation + console/network artifacts.
- Dependencies: W3-02, W3-04.
- Files: browser tests/evidence.
- Scope: M.

## Checkpoints

### Checkpoint A — sau W0
- [ ] Tất cả risk spike có kết quả go/no-go và provenance.
- [ ] P0/P1 threat model có mitigation.
- [ ] Capability map/dependency không đổi ngầm.

### Checkpoint B — sau W1-03
- [ ] Table copy P1 đóng bằng typed/composite/provider evidence.
- [ ] Core/app/provider tests pass; native UI evidence được inspect.
- [ ] Chưa có regression ở pre-existing dirty files.

### Checkpoint C — sau Wave 1
- [ ] Source review, terminal, diagrams, broker, provider/data slices có automated/runtime evidence riêng.
- [ ] Workspace fmt/check/clippy/test/release gates chạy lại.

### Checkpoint D — sau Wave 2
- [ ] Graphics/vector text, Luau, generative UI, provider breadth, CLI/MCP/JDBC đạt acceptance.
- [ ] Performance/security evidence được ghi.

### Checkpoint E — cuối
- [ ] Browser gateway/web shell/full matrix đạt acceptance.
- [ ] Prompt-to-artifact audit không còn requirement nào thiếu.
- [ ] STATUS.md chuyển state đúng lifecycle; chỉ move sang completed khi mọi gate đóng.
