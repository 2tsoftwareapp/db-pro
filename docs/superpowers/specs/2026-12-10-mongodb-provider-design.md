# Thiết kế MongoDB provider cho DB Pro

**Trạng thái:** Bản thiết kế chờ chủ sở hữu duyệt · **Ngày:** 2026-12-10 · **Source baseline:** `eb5b9ac1f4fbfb6e1377fd65bd69ea9b8145e0a3`

## Ý định

DB Pro cần thêm MongoDB như một provider dùng được trong ứng dụng native, không chỉ một tên trong danh sách connection. Người dùng đã chọn phạm vi đầu tiên gồm kết nối, duyệt collection, đọc document, filter, aggregate và chỉnh sửa document; cả URI `mongodb://` lẫn `mongodb+srv://` phải được hỗ trợ. Provider hiện có vẫn dùng contract chung của DB Pro. `vendor/` tiếp tục chứa nguồn thư viện bên thứ ba được patch khi cần; MongoDB adapter do DB Pro sở hữu nằm ở `crates/infrastructure/src/mongodb/`.

## Hiện trạng và ràng buộc

- Tại baseline SHA trên, `DriverType` có PostgreSQL, SQLite, MySQL, SQL Server và Oracle (`crates/core/src/domain/connection.rs:40-46`); MongoDB đang là card disabled (`crates/app/src/connection/config.rs:44`).
- `DbConnector`, `ProviderFactory` và `SqlDialect` là contract SQL (`crates/core/src/ports/`). `UiCommand` và `UiEvent` hiện mô tả query/table, chưa có collection/document (`crates/protocol/src/runtime_protocol.rs`). Không gắn MongoDB vào SQL dialect giả, bảng giả hoặc SQL editor.
- Connection metadata hiện tách password qua `SecretStore` (`crates/core/src/application/connection_service.rs`); URI có credential không được lưu nguyên văn hoặc ghi log.
- Cả `eframe`/`egui` đang phát hành và GPUI Kit đang chuyển đổi cần có đường MongoDB nhất quán. UI dùng component của `crates/ui` hoặc GPUI Kit và theme token; trạng thái loading/error/empty và kiểm chứng Light/Dark theo gate UI của repo.
- Mọi mutation phải nhắm đúng một document, có xác nhận phù hợp và xử lý `matched_count = 0` như conflict hoặc không tồn tại; không báo thành công khi chưa xác định kết quả.

## Contract và kiến trúc

```mermaid
flowchart LR
    UI[egui / GPUI document workbench] --> P[UiCommand / UiEvent document DTO]
    P --> S[DocumentService: policy, limits, conflict]
    S --> C[DocumentConnector port trong db-pro-core]
    C --> M[MongoDB adapter trong infrastructure]
    M --> D[Official mongodb Rust driver]
    D --> DB[(MongoDB)]
    S --> R[Connection registry và SecretStore hiện có]
```

1. Tách `ConnectionPort` (connect/disconnect/test) trong `db-pro-core` cho vòng đời chung; `ConnectionService` phụ thuộc port này thay vì `Box<dyn DbConnector>`. Giữ `DbConnector`/`ProviderFactory` của SQL provider ổn định. Thêm `DocumentConnector` và factory riêng cho `list_databases`, `list_collections`, `find`, `aggregate` và `update_one`. `CompositeConnector` đăng ký hai loại factory và giữ `Sql`/`Document` cùng inner handle trong active connection; `ConnectionRegistry` vẫn dùng connection ID hiện có. SQL operation trên document handle trả `Unsupported` rõ ràng, không tạo SQL connector giả. Capability không được báo `true` nếu UI/runtime chưa phục vụ.
2. `DocumentRequest` nêu rõ database, collection, filter/pipeline, projection/sort, page limit và deadline. `DocumentResult` giữ từng BSON document ở dạng bytes opaque cho round-trip và canonical Extended JSON cho hiển thị. `_id` đi qua biên dữ liệu với kiểu gốc; không dùng `serde_json::Number` làm nguồn sự thật cho `Int64`/`Decimal128`/`ObjectId`.
3. Đường connection/test/persistence dùng cùng connection ID, secret store và event lifecycle hiện tại. MongoDB có `DocumentCapabilities` riêng; capability SQL/table/DDL giữ disabled có lý do. Registry không trả một SQL connector giả cho MongoDB.
4. MongoDB adapter dùng official async Rust driver, không copy driver vào `vendor/` khi chưa có patch cụ thể. Chọn và pin phiên bản tương thích với Rust 1.100.1 lúc triển khai; xác minh API/lockfile sau khi pin.

## Hành vi sản phẩm

### Kết nối và khám phá

- Form MongoDB nhận URI chuẩn hoặc SRV, database mặc định, username và password. `ConnectionConfig` có phần Mongo riêng chứa URI **đã loại secret** và auth mode; không nhét URI vào `host`/`database` hay tạo port giả cho SRV. Validation Mongo riêng cho phép URI không auth, còn SCRAM yêu cầu credential phù hợp. URI có userinfo được tách credential và loại khỏi metadata trước khi lưu; password vào `SecretStore`. Không dùng quy tắc `normalize_password(...).trim()` hiện dành cho SQL vì khoảng trắng có thể là một phần password MongoDB. URI options có thể chứa secret cũng phải được tách hoặc bị từ chối, kể cả khi export profile qua `ConnectionConfig::without_secrets()`. Test phải kiểm tra metadata, export và log không chứa credential. Nếu cơ chế auth/TLS không thể biểu diễn hoặc kiểm chứng an toàn, form báo lỗi rõ ràng.
- Test Connection thực hiện server selection và `ping`, không coi `Client` construction là kết nối thành công. Mở connection hiển thị database/collection người dùng có quyền đọc; thiếu quyền được báo theo phạm vi, không biến thành danh sách rỗng giả.
- Explorer tách `database → collection`; không ánh xạ collection thành table hay đoán schema cột. Collection không có document có empty state riêng.

### Đọc, filter và aggregate

- `find` nhận filter Extended JSON, sort/projection có kiểm tra cú pháp BSON; trang kết quả có giới hạn server-side, chỉ hiện phần đã tải. Parse lỗi báo vị trí/ý nghĩa, không chạy một filter rộng hơn âm thầm.
- Aggregate nhận pipeline array Extended JSON. Đường đọc chỉ chấp nhận các stage đã được phân loại read-only; tối thiểu chặn `$out` và `$merge` vì chúng ghi collection. Stage chưa phân loại thất bại rõ ràng. Kết quả aggregate hiển thị read-only vì có thể không còn `_id`/nguồn cập nhật duy nhất.
- Giới hạn số document, kích thước trang, thời gian chạy và hủy request theo request ID; kết quả cũ không được ghi đè state của request mới.

### Sửa document

- Lát đầu chỉnh sửa **field top-level của một document đã đọc**, gồm thêm, đổi và bỏ field; `_id` bất biến. Nested fields/arrays có thể xem trong Extended JSON nhưng không sửa trực tiếp ở lát này. Đây là quyết định của người triển khai để giữ phép so sánh chống stale đúng và đường viết có thể kiểm chứng.
- UI giữ BSON gốc và chỉ gửi diff của field đã sửa. Adapter dùng `update_one` với `_id` kiểu BSON gốc cùng điều kiện giá trị gốc/`$exists` cho field đó; chỉ dùng `$set`/`$unset`, không thay cả document và không upsert. `matched_count = 0` trả `Conflict` hoặc `NotFound` sau kiểm tra rõ ràng; kết quả không chắc chắn sau timeout/connection loss phải báo `Unknown`, không retry write tự động.
- Không cho sửa field key mà MongoDB update path không biểu diễn an toàn (ví dụ key chứa `.` hoặc bắt đầu bằng `$`) cho tới khi có cách cập nhật riêng có test. Readonly connection chặn write ở UI, service và adapter. Confirmation hiển thị namespace và `_id` đích trước khi ghi.

## Ngoài phạm vi đợt đầu

- Insert/delete document, bulk write, multi-document transaction, schema inference thành table, SQL translation, server-side JavaScript, change streams, index management và MongoDB-specific backup.
- Hỗ trợ mọi cơ chế auth/TLS đặc thù mà URI có thể diễn đạt; cơ chế chưa có fixture phải được gate rõ.
- Đưa các thư viện SQLx/rusqlite/MongoDB vào `vendor/` chỉ vì cùng là driver. Việc patch dependency cần lý do, provenance và test riêng.

## Kiểm chứng và điều kiện hoàn tất

| Nhóm | Bằng chứng bắt buộc |
|---|---|
| Contract | Unit test BSON type round-trip, URI redaction gồm profile export và password có khoảng trắng, Mongo URI/SRV validation không cần host/port giả, capability/unsupported, filter/pipeline validation, request ID và giới hạn trang. |
| MongoDB runtime | Fixture disposable: connect/ping, quyền đọc và quyền từ chối, database/collection rỗng, find/filter/sort/limit, aggregate read-only, `$out`/`$merge` bị từ chối. |
| Mutation | Hai client cùng sửa một field: stale edit bị conflict; field khác không bị ghi đè; `_id` giữ nguyên; 0-match và timeout outcome đúng. |
| UI | egui và GPUI: đường connection → explorer → document → filter/aggregate → edit → refreshed read; normal/loading/error/empty, Light/Dark ở 1280×800, 1440×900, 1920×1080 theo gate repo. |
| URI | `mongodb://` live fixture; `mongodb+srv://` parse và live SRV fixture. Không tuyên bố Atlas/SRV runtime PASS nếu chưa có fixture thực. |
| Chất lượng | `cargo +1.100.1 fmt --all -- --check`, check/clippy/test workspace và release native build theo `AGENTS.md`; tách baseline failure khỏi regression. |

Không chuyển feature sang `COMPLETED` khi provider runtime hoặc UI gate còn pending. Tạo một plan directory `docs/plans/active/mongodb-provider/` khi thiết kế được duyệt, bám `W2-11 provider-mongodb` trong `docs/plans/active/dbx-parity-and-differentiators/CHECKLIST.md`.

## Quyết định và điểm cần duyệt

- **Người dùng đã chọn:** MongoDB trước; cả duyệt/đọc và filter/aggregate/chỉnh sửa; URI chuẩn và SRV.
- **Đề xuất của người triển khai:** edit một document bằng diff field top-level; insert/delete, nested edit và bulk write để đợt sau. Cả egui và GPUI nằm trong gate hoàn tất.
- **Cần chủ sở hữu duyệt trước khi viết product code:** phạm vi sửa field top-level và các mục ngoài phạm vi trên. Nếu cần CRUD đầy đủ/nested edit ngay, thiết kế an toàn mutation và fixture phải mở rộng trước khi triển khai.

## Nguồn ngoài repo

- [MongoDB Rust Driver release notes](https://www.mongodb.com/docs/drivers/rust/current/reference/release-notes/): phiên bản driver thay đổi và cần pin theo toolchain.
- [MongoDB Rust Driver BSON guide](https://www.mongodb.com/docs/drivers/rust/current/data-formats/bson/): BSON có các kiểu cần giữ chính xác qua UI.
- [MongoDB Rust Driver connection options](https://www.mongodb.com/docs/drivers/rust/current/connect/connection-options/) và [TLS guide](https://www.mongodb.com/docs/drivers/rust/current/security/tls/): URI chuẩn/SRV và TLS.
- [MongoDB Rust Driver aggregation guide](https://www.mongodb.com/docs/drivers/rust/current/aggregation/) và [MongoDB `$merge` reference](https://www.mongodb.com/docs/manual/reference/operator/aggregation/merge/): aggregate có thể ghi dữ liệu.
