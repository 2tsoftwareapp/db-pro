# Audit các màn hình chính: UI/UX so với DBX, performance, tổ chức code

Ngày 2026-12-30. Code đọc ở `main` `6af66ab4`. Không sửa code sản phẩm.

## Phạm vi và độ tin cậy

- **Đã kiểm (ảnh runtime):** Welcome, hộp thoại Data Source, Explorer, SQL editor + kết quả, lưới dữ liệu (xem và đang sửa), DDL, Quick Open, Settings, mất kết nối. Chỉ 1280×800, dark, SQLite mẫu.
- **Đã kiểm (đọc code):** 5 audit Codex (kết nối, explorer, lưới/bảng, performance, tổ chức code).
- **Chưa làm:** audit Codex cho SQL editor (quá giờ 2 lần: 30 và 40 phút). Light mode, 1440×900, 1920×1080, PostgreSQL runtime, đo với kết quả lớn, `cargo bench`.
- **DBX:** chỉ dựa trên README và release notes (v0.6.86), chưa chạy app, chưa xem ảnh.
- "✔" = mình đã mở code hoặc ảnh để xác nhận. Không đánh dấu = theo báo cáo Codex, chưa tự kiểm.

## Số đo

| Chỉ số | Kết quả |
|---|---|
| Khởi động tới khi chụp xong (delay capture 100ms, 5 lần) | 0,99–1,03s |
| RSS khi idle ở Welcome | ~93MB, CPU ~0,3% |
| Peak RSS, schema 3 bảng | 135MB |
| Peak RSS, schema 5.003 bảng, cây đang mở | 161MB (+26MB) |
| Binary release macOS | 70,7MB |

DBX công bố "25MB"; asset Linux của họ 47–52MB. Không cùng nền tảng nên không so trực tiếp được.

Số capture gồm cả bước chụp màn hình, không phải time-to-first-frame. Chưa đo key-to-paint hay frame time.

## Cần sửa trước (P1)

### Sai hoặc mất dữ liệu, bảo mật

1. ✔ **Bỏ chọn "Save password" vẫn lưu mật khẩu.** `save_password_mode` chỉ được UI ghi, không nơi nào đọc. `connection_editor_view/general.rs:235`, `connection_editor.rs:260`.
2. ✔ **Copy ô SQL `NULL` rồi paste thành chuỗi `'NULL'`.** `preview_cell_text` đổi Null thành `"NULL"`. `table_data_preview.rs:912`. Hai audit độc lập cùng báo.
3. ✔ **Xuất XLSX làm tròn `NUMERIC` lớn.** Số thập phân đi qua `f64`. `core/src/application/result_export.rs:298-314`.
4. **Copy ô text >64KiB đưa bản bị cắt vào clipboard và vẫn báo thành công.** `ui-adapter/src/translate/translate_map.rs:67`, `results_view.rs:194`.
5. **Sửa một kết nối đang mở: core ngắt phiên, workspace vẫn hiện như đang mở.** Phần ngắt phiên đã ✔ (`connection_update.rs:33`); hành vi UI chưa kiểm.

### Performance (ngưỡng là ước tính, chưa đo)

6. **Fetch All gửi truy vấn không giới hạn**, budget bộ nhớ chỉ áp sau khi đã nhận và clone kết quả. `fetch.rs:56-75`, `execution_events.rs:75-337`.
7. **Next page chạy lại SQL từ đầu với limit lớn hơn** → tổng dòng tải O(K×P²). Trang 50 với 200 dòng/trang ≈ 255.000 dòng đã tải lại. `fetch.rs:104-115`. Đi kèm: sort theo tiêu đề bị mất sau Next.
8. **Script nhiều statement:** `retain_sections` O(S²), định vị diagnostic O(D×L). `statement_sections.rs:112`, `highlighter.rs:264`.

### Điều hướng

9. ✔ **Chọn "Tab" trong Quick Open mở tab mới trùng nội dung** thay vì quay về tab đó. `command_palette/candidates.rs:128-138`, `extras.rs:176`.

## UI/UX nhìn từ người dùng DBX

### Thấy trực tiếp trên ảnh

| Vấn đề | Ghi chú |
|---|---|
| ✔ Cụm `Logic / <1 ms / Run` đè lên SQL | Câu dài bị che mất chữ (`FROM customers c JOIN orders o`). Đây là lỗi dễ thấy nhất. |
| ✔ Số driver sai | Welcome ghi "6 native drivers", hộp thoại ghi "6 drivers", danh sách có 7 (thiếu DuckDB ở thẻ Welcome, badge hardcode). |
| ✔ Activity rail ~17 icon không nhãn | Có 2 icon checklist gần giống nhau. DBX gọn hơn nhiều theo mô tả. |
| ✔ Welcome lặp hành động | "New Data Source", "Load sample", "Open file" xuất hiện ở cả sidebar và giữa màn hình. |
| ✔ Lưới dữ liệu chật ở 1280 | Inspector mở sẵn khi chưa chọn dòng, chiếm ~1/4; cột `total_cents` bị cắt; toolbar rớt dòng. |
| ✔ Mất kết nối: trạng thái lệch | Title bar và status bar đỏ, chấm ở ô chọn kết nối trong Explorer vẫn xanh. Nút "Re-fetch row" không hợp với câu SELECT tổng hợp. (State capture giả lập.) |
| ✔ Placeholder mật khẩu bị cắt | "Blank keeps the saved passw…", lại hiện cả khi tạo kết nối mới. |
| ✔ `id INTEGER?` cho khóa chính SQLite | Dấu nullable gây khó hiểu trên PK. |

### Luồng thao tác (theo audit)

- ✔ Chọn màu kết nối không được lưu (`translate_cmd.rs:121` gửi `color: None`). DBX có color-coded connections.
- ✔ Test Connection lần đầu: toast báo thành công nhưng form không hiện `Verified` (`runtime_events.rs:568` so với bản test chưa được ghi).
- Một kết nối đang timeout chặn chuyển sang kết nối khác từ Explorer.
- Restore tabs bỏ qua tab duyệt bảng.
- `Toggle Sidebar` không có tác dụng ngoài Query.
- Đổi WHERE/Apply khi đang sửa ô làm mất nội dung đang gõ.
- Quick Open chỉ tìm trong kết nối đang mở; không tìm được theo Group.
- SSH chỉ nhập được key, không nhập được password dù tầng tunnel hỗ trợ.
- Không kéo thả tên bảng/cột vào editor.

### So tính năng với DBX

- **Đã có:** cây schema đầy đủ, ghim bảng, menu chuột phải, Quick Open, formatter, snippets, history, mở file `.sql`, completion, WHERE/ORDER BY, staged edit có review, xuất CSV/JSON/Markdown/XLSX/INSERT, ER, schema compare, read-only.
- **Một phần:** màu/nhóm kết nối, restore tab, quick filter (chỉ dữ liệu đã tải), import (CSV, tối đa 500 dòng/lượt).
- **Thiếu:** import DBeaver/Navicat, export cấu hình mã hóa, auto-reconnect, proxy, import Excel, sửa cấu trúc SQLite bằng rebuild.

## Tổ chức code

Layering ở mức Cargo giữ đúng, không có chu trình. Số liệu dưới đây từ audit, chưa tự đếm lại.

| Vấn đề | Đề xuất nhỏ nhất |
|---|---|
| `QueryWorkbench`: 80 field, 89 khối `impl`, file chính 1.308 dòng | Gom ~24 field saved-queries thành một struct con |
| `MigrationShell`: 65 field, `impl` trải 35 file, phát event tay tới 11 panel | Gom danh sách nhận event về một chỗ |
| `table_copy_port.rs` trong GPUI tự dùng connector infrastructure | Chuyển implementation vào runtime |
| `LoadTableData` 9 field khai báo lại ở nhiều tầng | Một struct tùy chọn phân trang |
| `runtime/api.rs` ~1.800 dòng, 13 struct API | Tách `TableDataApi` |
| `UpdateTableRow`/`InsertTableRow`/`DeleteTableRow` không có nơi phát | Xóa sau khi chắc không có consumer ngoài |

✔ `AGENTS.md` đã lỗi thời: build package là `db-pro-gpui` (không phải `db-pro-native`), và `crates/ui` / `DbProTheme` / bench `result_grid_benchmarks.rs` không còn.

## Thứ tự đề xuất

1. PR "data safety": mục 1–4 (nhỏ, rủi ro thấp, mỗi mục có test).
2. PR "dễ thấy": overlay đè SQL, Quick Open tab, số driver, Verified, màu kết nối.
3. PR performance: giới hạn Fetch All và giữ sort khi Next; sau đó thêm benchmark cho highlight/sections/explorer.
4. Refactor `QueryWorkbench` dần, đi kèm các PR chạm vào nó.

## Cập nhật 2026-12-31: đã sửa và đã đo (chưa commit)

Cập nhật này thay cho các mục tương ứng ở trên.

### Đã sửa

- Save password: bỏ chọn thì mật khẩu chỉ giữ trong RAM, bản đã lưu bị xoá. Mật khẩu SSH không thuộc phạm vi tuỳ chọn này.
- Màu kết nối được lưu; Test Connection lần đầu hiện Verified; hiển thị đủ 7 driver.
- Copy/paste giữ đúng SQL NULL; XLSX ghi số không bảo toàn được dưới dạng text; ô bị cắt có tiền tố `[TRUNCATED]` và không copy được.
- `Logic / Run` nằm ở cột riêng, không đè SQL; Quick Open kích hoạt đúng tab đã mở.

### Kiểm chứng

- `cargo +nightly fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`: đạt.
- `cargo test --workspace --locked`: 2117 đạt, 0 lỗi.
- Sau đó chỉnh độ rộng cột lens (160 → 200px): chạy lại test `statement_lens` (3 đạt), build release, chụp lại màn query.
- Ảnh 1280×800 dark: query, connection editor, welcome.

### Chưa kiểm

Light mode, 1440×900, 1920×1080, thao tác bấm thật trên cửa sổ, PostgreSQL, Keychain thật, mở file xuất bằng Excel.

### Hạn chế còn lại

Backup/restore đọc mật khẩu từ kho lưu nên báo lỗi "password not found" với kết nối không lưu mật khẩu (`core/src/application/backup_service.rs`).

### Số đo performance (SQLite, Apple M1 16GB; tầng connector/hàm, không qua UI)

| Việc | Kết quả |
|---|---|
| Fetch All 100k dòng rộng | 294ms, RSS đỉnh 300MiB |
| Fetch All 1M dòng rộng | 3,7s, RSS đỉnh 1.862MiB |
| Next page trang 100 (chạy lại SQL) | 48,6ms; keyset: 1,3ms |
| Lint 50k dòng, 0 / 10k cảnh báo | 26ms / 1.267ms |
| Clone kết quả 1M dòng rộng trước khi cắt | 714ms, thêm khoảng 911MiB |

Thứ tự nên sửa: (1) chặn tích luỹ kết quả theo ngân sách byte và bỏ clone toàn bộ, (2) lập chỉ mục đầu dòng cho lint, (3) phân trang không chạy lại từ đầu.
