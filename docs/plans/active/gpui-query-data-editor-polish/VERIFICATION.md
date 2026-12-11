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

## Data view — Batch 1 (2026-12-11)

Baseline `HEAD`: `f619b9972ffd203ea9581d2eff5fd21e12c00db6` (branch `main`, không tạo commit). SHA-256 của tracked source diff trong phạm vi Batch 1: `26550f48b07c070c77c70a5fb9058d67baed67b9387092d373349b4a65d96d70`.

| Gate | Kết quả |
|---|---|
| `cargo +nightly fmt --all -- --check` | Fail, exit 1: formatter báo các diff ở nhiều file GPUI ngoài phạm vi Batch 1 và các file vốn đã dirty; không chạy formatter toàn workspace để tránh thay đổi chúng. |
| `rustfmt +nightly --check --edition 2021 --config skip_children=true` trên file Batch 1 | Pass, exit 0. |
| `CARGO_TARGET_DIR=/data/dev/work/db-pro/target cargo +1.100.1 build -p db-pro-gpui` | Pass, exit 0, `grep -c '^warning'` = 0. |
| `CARGO_TARGET_DIR=/data/dev/work/db-pro/target cargo +1.100.1 clippy -p db-pro-gpui --all-targets -- -D warnings` | Pass, exit 0, `grep -c '^warning'` = 0. |
| `CARGO_TARGET_DIR=/data/dev/work/db-pro/target cargo +1.100.1 test -p db-pro-gpui` | Pass, exit 0: 158 unit + 7 smoke tests passed; 0 failed, 0 ignored. |

Ảnh runtime được chụp bằng X11 từ sample SQLite; app content đặt ở kích thước yêu cầu, ảnh bao gồm viền cửa sổ. Sandbox chỉ cho ghi trong repo và `/tmp`, nên ảnh đang ở `/tmp`, chưa thể ghi vào `~/.agents/outputs/db-pro/artifacts/data-view-b1/`.

| Ảnh | Nội dung |
|---|---|
| `/tmp/data-view-b1-grid-light-1280.png` | Grid light, không có thay đổi chờ. |
| `/tmp/data-view-b1-grid-dark-1280x800.png` | Grid dark. |
| `/tmp/data-view-b1-table_preview_editing-light-1280x800.png` | Ô inline đang sửa; một hàng modified, một hàng new, một hàng pending-delete; dock hiện 3 changes. |
| `/tmp/data-view-b1-record-final-light-1280.png` | Record view light, hàng 1/4; ô chọn được và editor theo kiểu dữ liệu. |
| `/tmp/data-view-b1-table_preview-dark-1440x900.png` | Grid dark ở 1440×900. |
| `/tmp/data-view-b1-grid-light-1920x1080.png` | Grid light ở 1920×1080. |
| `/tmp/data-view-b1-table_preview_editing-dark-1920x1080.png` | Editing + modified/new/deleted dark ở 1920×1080. |

Ghi chú: sample SQLite đang read-only nên Apply bị disable trong ảnh và không thực hiện mutation runtime. Không đổi SQL generation hoặc provider mutation path trong Batch 1; vì vậy không thêm test SQL generation riêng cho PostgreSQL/SQLite. Smoke test hiện có xác nhận SQLite; chưa thu runtime evidence PostgreSQL.

Giới hạn còn mở: Ctrl-click/kéo chuột chưa nối vào chọn nhiều; một số trạng thái lỗi/read-only chưa đồng bộ trong Record view; Set DEFAULT, invalid tooltip, distinct suggestions và ảnh context menu/loading/error/empty chưa hoàn tất. Không có P0/P1 mới được xác định; các mục thiếu là P2 hoặc chưa xác minh.
