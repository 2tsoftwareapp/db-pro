# Findings

- P2: GPUI dùng 7 cỡ chữ và radius viết cứng; egui đã có thang số trong `crates/ui/src/theme/tokens/primitive.rs`. Đã tách sang crate dùng chung.
- P2: Command palette GPUI luôn sinh `LIMIT 100` (sai cho Oracle/SQL Server). egui có `select_top_snippet` đúng driver, nằm trong `crates/app` nên GPUI không dùng được.
- P2: GPUI chưa có Modify Table; egui có schema workbench (~1260 dòng logic không phụ thuộc egui, ~1360 dòng view egui).
- P2: Oracle routine/trigger `definition` để trống (nguồn nằm trong `ALL_SOURCE`/cột `LONG`); view dài hơn 4000 ký tự cũng để trống thay vì cắt.
- Baseline (không do thay đổi này): `clippy -D warnings` của `db-pro-ui`/`db-pro-app` fail ở `metadata_text/ui.rs:81`, `agent/agent_actions.rs:61,64` với toolchain 1.100.1.
