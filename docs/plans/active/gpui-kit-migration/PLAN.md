# GPUI Kit migration

State: IMPLEMENTING
Branch: main (owner override)

## Mục tiêu

Chuyển toàn bộ UI sản phẩm của DB Pro sang GPUI Kit theo từng lát cắt có thể chạy và đánh giá độc lập. Giữ binary egui hiện tại cho đến khi các luồng sản phẩm đã được chuyển và xác minh; sau cutover mới gỡ egui/eframe khỏi đường chạy sản phẩm.

## Phạm vi hiện tại

- Dùng phiên bản stable mới nhất của Rust và GPUI Kit tại thời điểm chốt từng lát cắt; hiện tại Rust `1.100.1`, GPUI Kit `0.12.0`. Binary egui chuyển tiếp đang dùng `eframe`/`egui` `0.38.0` và `muda` `0.22.1` mới nhất.
- Thêm binary GPUI chạy song song để xây dựng shell đầu tiên, không đổi binary mặc định.
- Với mỗi lát cắt, cập nhật các package trong workspace và dependency graph lên phiên bản phát hành mới nhất; sửa tương thích cần thiết cho stable Rust mới nhất, giữ `Cargo.lock`, rồi kiểm chứng build `--locked`.
- Chuyển dần shell, query editor/results, schema/table workflows, ER canvas và các luồng còn lại; tái sử dụng runtime/backend hiện có, tách protocol khỏi UI framework khi cần.
- Gỡ `egui`/`eframe` và cập nhật tài liệu kiến trúc sau khi không còn luồng sản phẩm phụ thuộc chúng.

## Ngoài phạm vi

- Không viết lại domain, database adapters, SQL safety hoặc runtime services chỉ vì đổi UI framework.
- Không khôi phục React/Tauri frontend đã archive.
- Không đổi domain/database behavior chỉ để nâng dependency; nếu package mới gây bất tương thích, sửa phần bị ảnh hưởng trong cùng lát cắt và ghi rõ giới hạn nếu chưa thể nâng an toàn.

## Kiến trúc đích

`db-pro-gpui` là UI shell; GPUI Kit cung cấp components và GPUI runtime. `db-pro-runtime` và provider services tiếp tục sở hữu tác vụ database. UI mới gửi command qua protocol độc lập với egui, nhận event có request ID, và giữ nguyên safety/cancellation/capability gates. Trong giai đoạn chuyển đổi, binary egui vẫn là đường chạy ổn định; hai toolkit không được trộn trong cùng một component tree.

## Điều kiện chấp nhận

- Toolchain chính xác được ghim ở stable mới nhất đã xác minh; CI/release dùng cùng pin.
- GPUI Kit release mới nhất biên dịch trên toolchain đó, không có patch cục bộ nếu upstream tương thích.
- Dependency graph được refresh tới package releases mới nhất tại checkpoint của lát cắt; mọi compatibility patch đều có kiểm chứng bằng build `--locked`.
- Binary GPUI mở được cửa sổ và hiển thị components đầu tiên; kiểm tra Light/Dark và kích thước cửa sổ trước khi nhận lát cắt UI là đạt.
- Mỗi lát cắt database theo dõi riêng PostgreSQL và SQLite, safety semantics, loading/error/empty states và runtime evidence.
- Binary hiện tại tiếp tục chạy trong giai đoạn migration; cutover chỉ khi mọi luồng nằm trong ma trận đã được chuyển và kiểm chứng.
- Sau cutover không còn dependency hoặc code UI egui/eframe trong sản phẩm đang phát hành.

## Lát cắt đang triển khai

1. Nâng pin Rust lên `1.100.1`, xử lý tương thích compiler/Cargo mới.
2. Thêm `crates/gpui-app` với GPUI Kit `0.12.0` và binary song song `db-pro-gpui`.
3. Biên dịch cả workspace và binary GPUI; thu runtime capture khi môi trường đồ họa cho phép.
4. Tách protocol, translator, generic command pump và event pump khỏi UI egui; GPUI đã nối `ListConnections` qua runtime.
5. Đã thêm form tạo/sửa connection trong GPUI Kit. Chỉnh sửa tải full `ConnectionConfig` qua runtime để giữ SSH/TLS và các cấu hình khác mà summary không chứa; mật khẩu không được trả từ config event.
6. Đã thêm query workbench đầu tiên: mở connection qua runtime, chạy/hủy script, xác nhận script destructive và hiển thị output qua GPUI Kit `DataTable`.
7. Đã thêm saved query list/save/open/rename/delete, query history và folder; query parameters, PostgreSQL/Oracle schema selector, cùng `Ctrl+Enter` / `⌘+Enter` đã được triển khai theo các lát riêng. Oracle schema selector dùng các owner thấy được qua `ALL_TABLES`, áp dụng `CURRENT_SCHEMA` theo query và khôi phục schema mặc định; quyền truy cập database không thay đổi. Oracle hiện cho phép scalar insert/update/delete với single-column primary key qua transaction atomic; direct single-statement DML auto-commit vì explicit/multi-statement transaction UI chưa được hỗ trợ. Query editor dùng GPUI Kit `TabBar`; editor/schema/parameters/execution/error/results riêng từng tab, có đóng tab với xác nhận SQL bẩn, chặn đóng khi query/transaction đang hoạt động, hủy query bằng `Esc` khi SQL editor đang focus và format SQL có thể undo. Connection workspace cũng có Close connection qua runtime `Disconnect`, hỏi xác nhận khi SQL/table edits chưa lưu và chặn khi query/transaction/provider request còn bận. SQLite runtime đã xác minh query tab, giữ workspace khi điều hướng, dirty-close, transaction close guard, disconnect/reconnect, hủy query, format/undo và chạy lại SQL; các xác nhận đã xem ở Light/Dark ba kích thước. Còn mở: PostgreSQL/MySQL transaction runtime và session teardown, completion, Oracle schema/parameter and broader row-preview runtime, cùng PostgreSQL parameter/runtime gates. Không coi parity hoàn tất.
8. Từng lát database phải kiểm tra PostgreSQL và SQLite độc lập. Lát query hiện có runtime evidence SQLite; PostgreSQL vẫn pending.
9. Mỗi lát refresh dependency graph tới các bản mới nhất còn tương thích với manifest. Major releases mới hơn phải được nâng trong các lát riêng, xử lý API/compiler compatibility và kiểm chứng `--locked`.
10. ER neighborhood tiếp tục giữ view bounded; GPUI lưu vị trí node theo connection/schema/focus trong metadata SQLite (migration v6). GPUI import node positions từ `dbpro.native.er-layouts-v1` làm fallback; Oracle schema overview/introspection hiện lấy các owner thấy được qua `ALL_TABLES` và trả FK mappings theo owner. Viewport zoom/pan cũ còn cần được chuyển hoặc disposition trước cutover. Runtime round-trip và ma trận SQLite/PostgreSQL/Oracle/visual vẫn là cổng kế tiếp.
