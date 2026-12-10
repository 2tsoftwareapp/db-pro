# Verification — GPUI Sidebar Table Parity

Trạng thái: `PLANNING` (chưa bắt đầu triển khai).

## Ma trận kiểm chứng dự kiến

| Đợt | Unit / Integration Tests | Provider Verification | Visual / Runtime Evidence |
| :--- | :--- | :--- | :--- |
| **Đợt 1** | `db-pro-core` SQL template & capability tests; `db-pro-gpui` `sidebar_model` tests | SQLite + PostgreSQL (quoting & capabilities) | Capture Dark/Light: Pinned section, Peek Structure, Context Menu |
| **Đợt 2** | Filter matcher (`schema.table`, fuzzy, regex, wildcard Include/Exclude), `build_rows` FK/Trigger | SQLite sample DB (FK `orders -> customers`) | Capture Dark/Light: Filter highlight, expanded FKs/Triggers |
| **Đợt 3** | Multi-select range/toggle, batch SQL builder, tab-close on drop | SQLite + PostgreSQL (độc lập) | Capture Dark/Light: Multi-select highlight + batch menu |
| **Đợt 4** | Introspection bulk tests (`indexes`, `comment`, `storage_bytes`), metadata migration v-next CRUD | SQLite + PostgreSQL độc lập (MySQL/Oracle/SQL Server capability-gated) | Capture Dark/Light: Virtual Groups + metadata mode (`size`/`comment`) |
| **Đợt 5** | Benchmark/test 5.000 bảng trong `sidebar_model` | n/a | Full matrix Light/Dark tại 1280×800, 1440×900, 1920×1080 |

## Quality Gates bắt buộc sau mỗi đợt

```bash
cargo +nightly fmt --all -- --check
cargo +1.100.1 clippy -p db-pro-core -p db-pro-gpui --all-targets -- -D warnings
cargo +1.100.1 test -p db-pro-core
cargo +1.100.1 test -p db-pro-gpui
```
