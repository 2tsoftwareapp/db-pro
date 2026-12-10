# Kiểm chứng — 2026-12-09

## 1. Claim

Codex; task `Review`; branch `main`, PR n/a.
Baseline SHA `8823bf3172fd4e869342ced7e6db6a7db8773bbd` + diff chưa commit.
Phạm vi: căn input singleline và clipboard native. Không đổi DB/provider.

## 2. Progress checkpoint

Đã sửa và tự kiểm chứng trên Linux/X11. Plan giữ `RUNTIME_VERIFY` vì clipboard
Wayland và các hệ điều hành khác chưa có bằng chứng thao tác trực tiếp.

## 3. Implementation handoff / review request

File: `crates/ui/src/components/input/{text,password,search}.rs`,
`crates/ui/src/components/input/tests/mod_tests.rs`, `crates/native-app/Cargo.toml`,
`Cargo.lock`, plan này và `docs/plans/STATUS.md`.

| Lệnh/kiểm tra thực sự chạy | Kết quả |
|---|---|
| `cargo +1.100.1 test -p db-pro-ui single_line_text_stays_centered --locked -- --nocapture` trước sửa | FAIL: text center 20, frame center 27 |
| `cargo +1.100.1 test -p db-pro-ui components::input --locked` sau sửa | 16 passed, 0 failed, 0 ignored |
| `cargo +nightly fmt --all -- --check` | PASS sau format test |
| `bash scripts/check-ui-architecture.sh` | PASS |
| `cargo +1.100.1 build -p db-pro-native --features capture --locked` | PASS |
| `cargo +1.100.1 build --release --locked -p db-pro-native` | PASS, 1m09s |
| `python3 /tmp/dbpro-input-capture.py` | 15 capture Xvfb PASS; không mutation |
| `python3 /tmp/dbpro-clipboard-smoke.py` | PASS X11: Ctrl+V, Ctrl+A/Ctrl+C, xclip đọc đúng chuỗi gốc |
| `git diff --check` | PASS |
| `bash .skills/perf-audit/scripts/perf-scan.sh` | FAIL do ambient RUSTUP_TOOLCHAIN=1.96.1 không đủ rust-version; không phải bằng chứng lỗi source |

Smoke clipboard ban đầu fail vì tọa độ không tính vị trí cửa sổ khôi phục; script
đã đưa cửa sổ thử về (0,0), sau đó round-trip pass. Một lượt script ctypes lỗi
khởi tạo X display; thêm kiểm tra handle trước khi dùng. Không sửa sản phẩm để né test.

Ảnh: `/home/vietis/.agents/outputs/db-pro/artifacts/input-alignment/`.
Đã xem ảnh before và Light/Dark sau sửa ở ba kích thước; chữ/placeholder căn giữa.
Ảnh capture empty/error đủ Light/Dark; populated chỉ Dark. Không claim hoàn tất
hover/focus/full-state matrix hoặc sửa lỗi scroll clipping kế thừa.

Release binary: `/data/cargo-target/release/db-pro-native`.
Chưa restart app người dùng; cần mở binary mới để dùng các sửa đổi.
Không chạy toàn workspace test/check/clippy, benchmark hoặc test provider.
Không commit/PR; không cập nhật memory.

## 4. Review outcome

Self-review trên baseline SHA ở §1 + diff; không có phê duyệt độc lập.
Verdict `ACCEPT WITH P2`; P0=0/P1=0, còn P2 về ma trận runtime chưa kiểm chứng
và clipping ngoài scope như §3. Không khẳng định toàn UI sạch lỗi.

## 5. Research / audit handoff

n/a. Nguồn implementation: các file §3 tại baseline SHA ở §1 + diff;
installed egui 0.38.0 `theme/default_style.rs` và egui-winit 0.38.0 `clipboard.rs`.

## 6. Tổng kết bằng tiếng Việt

Input singleline đã căn giữa, search giữ hàng ổn định khi hiện nút clear;
clipboard hệ thống được bật và round-trip X11 pass. Native release build pass.
Wayland và ma trận visual còn lại vẫn pending; không suy diễn từ X11.
