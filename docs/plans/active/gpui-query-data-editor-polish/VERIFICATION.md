# Verification

Toolchain: `cargo +1.100.1`.

| Gate | Kết quả |
|---|---|
| `clippy -p db-pro-gpui -p db-pro-design-tokens --all-targets -D warnings` | sạch |
| `clippy -p db-pro-infrastructure --all-targets -D warnings` | sạch |
| `clippy -p db-pro-ui -p db-pro-app` | fail do 3 lint baseline (FINDINGS), sạch khi `-A` các lint đó |
| `test -p db-pro-gpui` | 132 + 7 passed |
| `test -p db-pro-ui` | 830 passed |
| `test -p db-pro-infrastructure --lib oracle` | 6 passed |
| `check -p db-pro-native` | đạt |
| `scripts/check-ui-architecture.sh` | PASS; guard mới đã thử với file vi phạm |
| `fmt --check` (gpui, infrastructure, design-tokens, ui) | đạt |

Runtime (Xvfb, 1280×800), ảnh ở `~/.agents/outputs/db-pro/artifacts/gpui-sidebar/round2/` và `.../gpui-tokens/`:
- SQLite sample: menu bảng/cột, Ask Agent mở Agent với prompt, Drop Table mở tab SQL, phím mũi tên trong cây.
- Oracle Na21.Paas: Views 111 / Funcs 33 / Triggers 33, nhóm schema PAAS_DEV/SYS/SYSTEM/XDB.
- PostgreSQL staging: nhóm schema.
- Query + Connections light/dark sau khi đổi token.

Chưa có: 1440×900, 1920×1080; Modify Table.
