# Capability Map — DBX parity và differentiators cho DB Pro

Trạng thái: **IMPLEMENTING**  
Baseline DB Pro: `fcc8f3605e4d0cf173d660bc79707ef683fae0ca` (`main`)  
DBX tham chiếu: `t8y2/dbx` tại `2ee4168b4f1928f3e9db34a3c524d1a6d4ed41e8`  
Ngày lập: 2026-11-30

## Mục tiêu

DB Pro phải đạt parity theo năng lực với DBX, không sao chép giao diện, đồng thời hoàn thiện sáu differentiator do chủ sở hữu yêu cầu: GPU/text vector, terminal Ghostty-VT, code review, generative UI/diagram, plugin Luau hot-reload và browser/WASM/WebGPU.

“Parity” được đo bằng ma trận provider, workflow, automation, runtime và bảo mật bên dưới. Claim “100+ databases” của DBX không được coi là đã được chứng minh; mục tiêu tương ứng của DB Pro là các native connector cốt lõi cộng một JDBC bridge có giới hạn và kiểm soát, với bằng chứng runtime riêng cho từng provider.

## Track A — parity thực tế với DBX

| Module id | Trách nhiệm | Phụ thuộc |
|---|---|---|
| `provider-contract` | Hợp đồng connector, capability registry, typed values, cancellation, conformance và provider matrix chung | — |
| `provider-mysql` | Hoàn thiện provider MySQL hiện có: transaction, introspection, DDL, backup và UI/runtime evidence | `provider-contract` |
| `provider-sqlserver` | Hoàn thiện SQL Server hiện có, đóng các capability còn giả và native/runtime gaps | `provider-contract` |
| `provider-redis` | Redis keyspace, command/query, scan, TTL, capability và safety riêng | `provider-contract` |
| `provider-mongodb` | MongoDB connection, database/collection, document query/mutation và typed BSON boundary | `provider-contract` |
| `provider-duckdb` | DuckDB embedded/file connection, analytics query, typed values và import/export | `provider-contract` |
| `provider-clickhouse` | ClickHouse HTTP/native transport, query/introspection, capability và typed values | `provider-contract` |
| `provider-oracle` | Oracle connection, query, schema introspection, DDL và capability gating | `provider-contract` |
| `provider-elasticsearch` | Elasticsearch/OpenSearch-compatible index, search, mapping và mutation safety | `provider-contract` |
| `provider-jdbc-bridge` | JDBC driver allowlist, subprocess cục bộ, schema/query RPC, timeout/cancel và provenance | `provider-contract`, `host-capability-broker` |
| `table-copy-integrity` | Typed, keyed và atomic DB→DB copy; chặn mất kiểu/null/binary và conflict sai | `provider-contract` |
| `data-workflows` | Schema diff/migrate, data compare/sync, import preview, export, dump/restore và scheduled tasks trên mọi capability được hỗ trợ | `provider-contract` |
| `cli-workbench` | CLI chính thức cho connect/test/query/export/schema, dùng chung service và safety policy | `host-capability-broker`, `provider-contract` |
| `mcp-server` | MCP server expose tool có kiểu, confirmation, audit, cancel và least privilege | `host-capability-broker`, `provider-contract` |
| `host-capability-broker` | Nguồn duy nhất cho permission, confirmation, audit, credential reference, resource limit và policy cho CLI/MCP/web/plugin | — |
| `browser-gateway` | HTTP/WS gateway cho browser: authn/authz, session, query policy, credential custody, audit, limit và cancellation | `host-capability-broker`, `provider-contract` |
| `web-shell` | WASM client, WebGPU/WebGL fallback, transport adapter, persistence/menu/clipboard capability matrix | `browser-gateway`, `graphics-backends` |

## Track B — sáu differentiators

| Module id | Trách nhiệm | Phụ thuộc |
|---|---|---|
| `source-review` | General/SQL syntax highlighting, unified + split diff, hunk navigation, review model và patch preview có kiểm chứng | — |
| `terminal-workbench` | Ghostty-VT, PTY host, terminal tabs, input/output, resize, copy/paste, cancellation, trust và resource limits | — |
| `graphics-backends` | WGPU foundation, Metal/DX12/Vulkan/WebGPU selection, diagnostics, fallback và feature gates | — |
| `vector-text` | GPU glyph-outline shaping/cache/render adapter, zoom/motion sharpness và fallback | `graphics-backends` |
| `vector-diagrams` | Flowchart/sequence IR, deterministic layout/routing, pan/zoom/minimap, vector export và accessibility metadata | — |
| `generative-ui` | AI output chỉ được tạo allowlisted UI IR hữu hạn; canonical native component renderer, validation và trust boundary | `vector-diagrams`, `host-capability-broker` |
| `luau-plugin-runtime` | Luau sandbox, typed host API, capability broker, provenance/trust, CPU/memory limits, atomic hot-reload và rollback | `host-capability-broker`, trust/sandbox gate |

## Dependency DAG

```text
provider-contract ──► provider-mysql ──┐
                 ├─► provider-sqlserver ├─► data-workflows
                 ├─► table-copy-integrity┤
                 ├─► provider-redis     │
                 ├─► provider-mongodb   │
                 ├─► provider-duckdb    │
                 ├─► provider-clickhouse│
                 ├─► provider-oracle    │
                 └─► provider-elasticsearch

host-capability-broker ──► cli-workbench
                        ├─► mcp-server
                        ├─► provider-jdbc-bridge
                        ├─► generative-ui
                        └─► browser-gateway ──► web-shell
                                              ▲
graphics-backends ──► vector-text ─────────────┘

source-review       (độc lập)
terminal-workbench  (độc lập; spike Ghostty/PTY trước)
vector-diagrams ──► generative-ui
luau-plugin-runtime (độc lập về UI; chặn bởi trust/sandbox gate)
```

## Thứ tự triển khai

### Wave 0 — chứng minh rủi ro và hợp đồng

1. Chốt capability/security matrix và khoảng trống Track A trên HEAD thực tế.
2. Spike dual renderer `glow` + `wgpu`, chọn backend và đo fallback.
3. Spike Ghostty `libghostty-vt` với Zig/version/artifact provenance.
4. Spike Luau sandbox, CPU/memory limit, host API và rollback.
5. Spike `wasm32-unknown-unknown`, browser transport và credential boundary.
6. Spike gateway threat model, auth/session/confirmation/audit.
7. Chốt split-diff/highlight contract và tích hợp patch preview.

### Wave 1 — các vertical slice độc lập

- `table-copy-integrity` (P1: typed values + explicit conflict key)
- `source-review`
- `terminal-workbench`
- `vector-diagrams`
- `host-capability-broker`
- `provider-contract` hardening
- Hoàn thiện `provider-mysql`, `provider-sqlserver`, `data-workflows`

### Wave 2 — nền tảng khác và automation

- `graphics-backends` → `vector-text`
- `luau-plugin-runtime` sau khi sandbox gate đạt
- `vector-diagrams` → `generative-ui`
- `provider-redis`, `provider-mongodb`, `provider-duckdb`, `provider-clickhouse`, `provider-oracle`, `provider-elasticsearch`
- `cli-workbench`, `mcp-server`
- `provider-jdbc-bridge` sau trust/process gate

### Wave 3 — browser delivery

- `browser-gateway`
- `web-shell` với WebGPU + WebGL fallback
- Kiểm chứng browser riêng cho credential, destructive query, cancellation, persistence và offline/error states

## Gate dùng chung

- **Bảo mật P0/P1:** mọi mutation phải qua canonical safety/confirmation; plugin/JDBC/MCP/web không nhận raw native credential vượt broker; AI output bị giới hạn schema/size/layout; audit không chứa secret.
- **Provider:** mỗi provider có supported / partial / unsupported capability rõ ràng; test provider này không chứng minh provider khác.
- **Rust:** fmt, check, clippy, test workspace và release build được ghi đúng kết quả; inherited failure tách khỏi regression.
- **Native UI:** Light/Dark, 1280×800, 1440×900, 1920×1080 và normal/loading/error/empty states cho surface thay đổi.
- **Browser:** WebGPU và WebGL fallback, console/network, auth/session, secret boundary, destructive confirmation, cancel và reconnect.
- **Performance:** baseline trước/sau cho frame time, latency, memory và artifact size; không claim cải thiện nếu chưa đo.
- **Hoàn tất:** source, automated, provider runtime, native UI runtime và browser runtime evidence được phân loại riêng; không dùng source inspection thay cho runtime.

## Ngoài phạm vi

- Không khôi phục React/Vite/Tauri-webview frontend đã archive.
- Không clone pixel-for-pixel DBX hoặc import plugin không có provenance.
- Không coi static `TerminalBlock`, one-shot shell, SQL-only highlighter, unified diff, ER-only diagram hoặc metadata extension registry là capability đã hoàn thành.
- Không tự giảm “100+” thành con số thấp hơn mà không có quyết định của chủ sở hữu; JDBC bridge phải có bằng chứng thực tế trước khi claim bao phủ.
