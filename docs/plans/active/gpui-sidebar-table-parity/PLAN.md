# Kế hoạch Nâng cấp Sidebar Table Explorer (GPUI) theo DBX Parity

- **Ngày lập**: 2026-12-10
- **Trạng thái**: `PLANNING`
- **Tham chiếu phân tích**: `dbx_sidebar_table_analysis.md` (`t8y2/dbx` @ `e0ef86153753c23131baf04c5ffb0ba9e5f455bf`)
- **Baseline DB Pro**: `main` @ `93a69053` (`crates/gpui-app/src/query_workbench/sidebar_{model,objects,view}.rs`)
- **Nguyên tắc**:
  - Parity theo **năng lực**, không clone giao diện; giữ phong cách gọn, ít nhiễu của `gpui-kit` và design tokens (`db-pro-design-tokens`).
  - **Database Safety là bắt buộc**: mọi thao tác thay đổi/xóa (`Drop`, `Truncate`, `Empty`, `Rename`, `Vacuum`, `Maintenance`) phải sinh SQL bằng identifier quoting theo dialect trong `core`, đi qua **Preview SQL**, **Production Guard**, **Read-Only guard**, không bao giờ ghép chuỗi SQL thô.
  - **Capability-gated theo từng provider** (PostgreSQL, SQLite, MySQL, SQL Server, Oracle độc lập). Các engine DB Pro chưa hỗ trợ (MongoDB, Elasticsearch, Neo4j/Graph, plugin system) nằm **ngoài phạm vi**.

---

## 1. Hiện trạng Sidebar GPUI & Khoảng trống (Gap Analysis)

### Đã có trên `main` (`93a69053`)
- `sidebar_objects.rs`: thanh chọn loại đối tượng (`Tables`, `Views`, `Funcs`, `Triggers`) kèm số lượng và virtual list `v_virtual_list`.
- `sidebar_view.rs` + `sidebar_model.rs`:
  - Lọc phẳng theo tên bảng và tên cột (`contains` không phân biệt hoa/thường).
  - Nhóm bảng theo `schema` khi có nhiều schema, đóng/mở schema, điều hướng cây bằng phím mũi tên (`Up/Down/Left/Right/Enter`).
  - Mở rộng 1 bảng để xem danh sách `columns` kèm badge `PK` / `FK` / `NULL`.
  - Context menu cơ bản cho Table: `View Data`, `Select Rows`, `ER Diagram`, `Show DDL`, `Ask Agent`, `Copy Name`, `Copy Full Name`, `Reload Schema`, `Drop Table…` (mở SQL trong tab mới).
  - Context menu cho Column (`Insert Name`, `Copy Name`) và Object (`Definition`, `Copy Name`).
- `UiSchemaSummary` (`crates/protocol/src/runtime_schema_types.rs`) đã có sẵn `table_details` (`columns`, `foreign_keys`, `row_count`), `views`, `functions`, `triggers` (`enabled`, `table_name`).

### Khoảng trống cần lấp theo thứ tự ưu tiên

| Khu vực | Hiện tại | Mục tiêu parity | Cần sửa `core` / `protocol` / `runtime`? |
| :--- | :--- | :--- | :--- |
| **Context Menu & SQL Gen** | 9 mục phẳng; chưa có `Generate SQL`, `Copy Structure`, `Peek Structure`, `Truncate`/`Empty`, `Rename`, `Export Data` | Menu gom nhóm gọn (`Data`, `Structure`, `SQL`, `Copy`, `Organize`, `Danger`); sinh `SELECT/INSERT/UPDATE/DELETE/DDL`; copy structure TSV/Markdown; Peek Structure read-only | `core`: thêm SQL template generator chuẩn dialect (không cần protocol mới cho phần sinh SQL) |
| **Pinned & Locate** | Chưa có | Ghim bảng hay dùng lên đầu sidebar (lưu theo connection); nút **Locate Active Tab** mở rộng & cuộn tới bảng đang mở hoặc bảng dưới con trỏ SQL | Không (lưu local metadata / settings) |
| **Search & Filter** | Chỉ `contains` 1 kiểu; không highlight; không persistent filter | Hỗ trợ `schema.table`, `fuzzy`/`contains`/`regex` (báo lỗi regex), highlight đoạn khớp, `Enter` mở kết quả đầu, bộ lọc Include/Exclude bền vững theo connection/schema | Không |
| **Table Sub-nodes** | Chỉ hiện `Columns` | Hiện nhánh con `Columns`, `Foreign Keys` (đã có data), `Triggers` (lọc từ `summary.triggers`, hiện icon disabled), và `Indexes` (Đợt 4) | Đợt 2: không; Đợt 4 (`Indexes`): có (`protocol` + `runtime` + provider introspection) |
| **Multi-Select & Batch** | Chỉ chọn đơn | `Shift+Click`, `Cmd/Ctrl+Click`; phím tắt `Cmd+C`, `F2`, `Delete`; Batch `Copy Names`, `Show DDL`, `Ask Agent`, `Export Data`, `Empty/Truncate/Drop` có xác nhận | Đợt 3: `core` (batch SQL builder); batch export dùng lại luồng export hiện có |
| **Metadata phụ & Virtual Groups** | Chỉ hiện tên bảng + số cột | Hiển thị phụ (`row_count` / `comment` / `size` / `hidden`), **Table Virtual Groups** (thư mục ảo lồng nhau lưu trong metadata SQLite), bảo trì theo engine (`VACUUM`, `ANALYZE`, `OPTIMIZE`, `AUTO_INCREMENT`) | Có (`protocol` + `runtime` + SQLite metadata migration mới cho Virtual Groups/Pins/Filters) |
| **Schema lớn & Polish** | Virtual list cơ bản | Sticky schema header, ẩn tiền tố bảng, mật độ dòng (`compact`/`normal`), cấu hình hành vi double-click (`view_data` / `new_tab` / `structure`) | Không (chỉ `Settings` + UI) |

---

## 2. Lộ trình Triển khai (5 Đợt Độc lập)

### Đợt 1 — Nâng cấp Context Menu Table, SQL Generation, Pinned Tables & Locate Active Tab
**Mục tiêu**: Tăng năng suất thao tác bảng hằng ngày ngay lập tức, hoàn toàn an toàn, hầu hết là `core` + `gpui-app`.

1. **SQL Template & Structure Copy trong `crates/core`**:
   - Tạo helper thuần (kèm unit test cho PG, SQLite, MySQL, SQL Server, Oracle):
     - `generate_table_sql(driver, table, kind)` với `kind ∈ {Select, Insert, Update, Delete, Rename, Empty, Truncate}` (dùng `qualified_sql_name` / `quote_sql_identifier`).
     - Capability helper `table_mutation_capabilities(driver)` (ví dụ SQLite không hỗ trợ `TRUNCATE` → capability-gate rõ ràng, chỉ bật `Empty Table` dùng `DELETE FROM`; PG hỗ trợ `CASCADE` cho `DROP`/`TRUNCATE`).
     - `format_table_structure_tsv(table)` và `format_table_structure_markdown(table)`.
2. **Tổ chức lại Context Menu Table (`sidebar_model.rs`, `sidebar_view.rs`)**:
   - Primary actions trên cùng: `View Data`, `Open in New Tab`, `New Query`, `Peek Structure`, `Show DDL`.
   - Nhóm con gọn bằng submenu / separator rõ ràng:
     - **Generate SQL**: `SELECT`, `INSERT`, `UPDATE`, `DELETE` (mở vào tab SQL hoặc copy thẳng).
     - **Copy**: `Copy Name`, `Copy Qualified Name`, `Copy Structure (TSV)`, `Copy Structure (Markdown)`.
     - **Organize & Tools**: `Pin / Unpin Table`, `ER Diagram`, `Export Data`, `Ask Agent`, `Reload Schema`.
     - **Danger** (cuối menu, style danger, tự khóa/ẩn hợp lý khi connection là `readonly`): `Rename Table…`, `Empty Table…`, `Truncate Table…` (capability-gated), `Drop Table…`.
   - Mọi thao tác Danger mở Preview SQL + chạy qua luồng xác nhận destructive/production guard hiện có (không bao giờ thực thi im lặng).
3. **Peek Structure (Read-only quick view)**:
   - Dialog/drawer xem nhanh danh sách cột (`PK`/`FK`/`NN`/type), foreign keys và triggers của bảng mà không rời tab SQL đang viết.
4. **Pinned Tables**:
   - Khu vực **Pinned** thu gọn được ngay dưới thanh filter (chỉ hiện khi có ≥ 1 bảng được ghim của connection hiện tại).
   - Click để mở nhanh `View Data`, nút unpin nhanh, lưu bền vững theo `connection_id` (mở rộng session/local store hoặc metadata SQLite).
5. **Locate Active Tab**:
   - Nút icon nhỏ trên header sidebar: tìm bảng của tab Table Preview đang mở, hoặc tên bảng gần con trỏ trong SQL Editor; tự mở rộng schema tương ứng, đặt `SidebarCursor` và `scroll_to_item`.

**Cổng nghiệm thu Đợt 1**:
- Unit test `core` cho toàn bộ SQL template & capability flags trên 5 dialect.
- Unit test `sidebar_model` cho menu theo `readonly` và theo provider capability.
- Runtime capture Dark/Light xác nhận Pinned section, Peek Structure, Locate Active Tab.

---

### Đợt 2 — Tìm kiếm Nâng cao, Persistent Table Filters & Nhánh con Table (`Columns` / `FKs` / `Triggers`)
**Mục tiêu**: Tìm bảng/cột nhanh hơn trên schema hàng trăm bảng và xem đầy đủ quan hệ con ngay trong cây.

1. **Nâng cấp thanh Filter (`sidebar_view.rs`, `sidebar_model.rs`)**:
   - Hỗ trợ cú pháp `schema.table` (tách schema/table query).
   - 3 chế độ khớp: `Contains` (mặc định), `Fuzzy`, `Regex` (nút toggle nhỏ gọn ngay trên thanh filter; highlight viền đỏ + tooltip lỗi khi regex không hợp lệ).
   - Highlight đoạn văn bản khớp trên tên bảng và cột.
   - Nhấn `Enter` trong ô filter mở thẳng bảng đầu tiên khớp kết quả; `Esc` xóa filter và trả focus về cây.
2. **Persistent Table Name Filters**:
   - Context menu trên header Schema / nút filter: mở dialog cấu hình danh sách mẫu **Include** và **Exclude** (wildcard `*` / `?` kiểu glob/LIKE).
   - Lưu theo `(connection_id, schema)`, hiển thị nhãn `Filtered` cạnh số lượng bảng khi bộ lọc đang bật.
3. **Cấu trúc con dưới Table node**:
   - Khi mở rộng bảng, ngoài `Columns` hỗ trợ hiển thị thêm 2 nhóm con có sẵn dữ liệu từ `UiSchemaSummary`:
     - `Foreign Keys` (tên FK, `from_col -> to_table.to_col`, context menu `Copy Name`, `Jump to Referenced Table`).
     - `Triggers` (lọc theo `table_name`, hiện badge/dim nếu `enabled == false`, context menu `Open Definition`, `Copy Name`).
   - Giữ tùy chọn hiển thị gọn (chỉ hiện nhóm `Foreign Keys` / `Triggers` khi bảng thực sự có phần tử > 0, tránh phình cây vô ích).

**Cổng nghiệm thu Đợt 2**:
- Unit test matcher (`schema.table`, `fuzzy`, `regex` hợp lệ & không hợp lệ, Include/Exclude wildcard).
- Unit test `build_rows` cho nhánh `Columns` / `Foreign Keys` / `Triggers`.
- Runtime capture với sample SQLite (có FK `orders -> customers`) và xác minh keyboard navigation vẫn mượt.

---

### Đợt 3 — Multi-Selection, Phím tắt Sidebar & Batch Operations
**Mục tiêu**: Thao tác cùng lúc trên nhiều bảng (copy danh sách, xem gộp DDL, xuất dữ liệu, hỏi AI, hoặc dọn nhiều bảng an toàn).

1. **Multi-Selection state (`SchemaSidebar`)**:
   - `selected_tables: HashSet<String>` + `selection_anchor: Option<String>`.
   - `Click` chọn đơn; `Shift+Click` chọn khoảng theo thứ tự hiển thị hiện tại; `Cmd/Ctrl+Click` bật/tắt chọn rời rạc; `Esc` hoặc click vùng trống bỏ chọn.
2. **Phím tắt khi focus cây sidebar**:
   - `Cmd/Ctrl+C`: copy tên bảng đang chọn (nhiều bảng nối bằng `\n` hoặc `, `, tùy chọn có schema).
   - `F2`: mở `Rename Table…` (khi chọn 1 bảng và không `readonly`).
   - `Delete` / `Backspace`: mở xác nhận `Drop Table(s)…` (khi không `readonly`).
   - `Cmd/Ctrl+R` (hoặc nút Refresh): reload schema.
3. **Batch Context Menu & Safe Execution**:
   - Khi `selected_tables.len() > 1`, context menu tự chuyển nhãn sang dạng batch (`(N tables)`):
     - `Copy Names (N)` / `Copy Qualified Names (N)`
     - `Show DDL (N tables)` (gộp DDL vào 1 tab SQL)
     - `Ask Agent (N tables)` (gửi ngữ cảnh nhiều bảng)
     - `Export Data (N tables)` (chuyển sang Data Tools / batch export với danh sách bảng đã chọn)
     - `Empty Tables (N)…` / `Truncate Tables (N)…` / `Drop Tables (N)…` (Preview toàn bộ danh sách câu SQL, Production Guard, Read-Only guard, tự đóng các tab liên quan nếu bảng bị drop thành công).

**Cổng nghiệm thu Đợt 3**:
- Unit test chọn khoảng `Shift+Click`, toggle `Cmd+Click`, bảo toàn selection khi đóng/mở nhánh.
- Unit test batch SQL generation & đóng tab liên quan sau khi drop.
- Kiểm chứng thực tế trên SQLite và PostgreSQL (hoặc ghi rõ nếu PG chưa chạy live).

---

### Đợt 4 — Metadata Enrichment (`Indexes`, `Comment`, `Size`), Virtual Groups & Engine Maintenance
**Mục tiêu**: Đưa đủ metadata chiều sâu vào cây bảng, thêm nhóm ảo tổ chức bảng, và các lệnh bảo trì an toàn theo từng engine.

1. **Mở rộng Introspection & Protocol (`core`, `infrastructure`, `protocol`, `runtime`)**:
   - Bổ sung vào `UiTableSummary`:
     - `indexes: Vec<UiSchemaIndex>` (tên, cột, `unique`, `primary`)
     - `comment: Option<String>`
     - `storage_bytes: Option<u64>`
   - Triển khai và kiểm chứng độc lập cho **PostgreSQL** (`pg_indexes`, `obj_description`, `pg_total_relation_size`) và **SQLite** (`PRAGMA index_list`/`index_info`, `dbstat` nếu bật hoặc `None`); đánh dấu rõ capability cho MySQL / SQL Server / Oracle.
   - Hiển thị nhánh con `Indexes` dưới Table node (context menu `Copy Name`, `Drop Index…` qua SQL preview) và tùy chọn hiển thị phụ trên dòng Table (`Hidden` / `Row Count` / `Comment` / `Size`).
2. **Table Virtual Groups**:
   - Schema migration mới trong metadata SQLite (`sidebar_virtual_groups` + `sidebar_virtual_group_members`, scope theo `connection_id` + `schema`).
   - Hỗ trợ tạo nhóm / nhóm con, đổi tên nhóm, xóa nhóm (chỉ xóa nhóm ảo, giữ nguyên bảng thật), bật/tắt hiển thị nhóm ảo.
   - Di chuyển 1 hoặc nhiều bảng vào nhóm qua context menu `Move to Group → [Nhóm / New Group / Remove from Group]` (và kéo-thả nếu GPUI drag handler ổn định).
3. **Engine-Specific Safe Maintenance (Capability-Gated)**:
   - PostgreSQL: `VACUUM`, `VACUUM ANALYZE`, `VACUUM FULL` (Preview SQL + Production Guard + nút Cancel).
   - SQLite: `VACUUM`, `ANALYZE` (ở mức database/table hợp lệ).
   - MySQL: `ANALYZE TABLE`, `CHECK TABLE`, `OPTIMIZE TABLE`, `ALTER TABLE ... AUTO_INCREMENT = N`.

**Cổng nghiệm thu Đợt 4**:
- Integration test introspection trên SQLite và PostgreSQL (riêng biệt).
- Migration test cho bảng metadata Virtual Groups + round-trip CRUD.
- Test capability gating đảm bảo không sinh SQL không hỗ trợ trên SQLite/PG.

---

### Đợt 5 — Tối ưu Schema Lớn & Tùy biến Trải nghiệm (Polish)
**Mục tiêu**: Trải nghiệm mượt với schema lớn (hàng nghìn bảng) và tùy biến phù hợp thói quen người dùng.

1. **Tùy biến trong `Settings` (`db_pro_core::domain::history::Settings`)**:
   - `sidebar_object_info_mode`: `hidden` | `row_count` | `comment` | `size`
   - `sidebar_double_click_action`: `view_data` | `new_tab` | `structure`
   - `sidebar_density`: `compact` | `normal`
   - `sidebar_hidden_table_prefixes`: `Vec<String>` (rút gọn hiển thị prefix lặp lại, vẫn giữ tên đầy đủ trong tooltip & copy)
2. **Sticky Schema Header & Hiệu năng**:
   - Ghim tên schema hiện tại ở đỉnh danh sách khi cuộn qua danh sách bảng dài.
   - Benchmark/kiểm chứng render và lọc với 5.000 bảng trong `sidebar_model` (không block UI thread).
3. **Visual Acceptance Matrix**:
   - Chụp và kiểm tra ảnh runtime Light & Dark tại `1280×800`, `1440×900`, `1920×1080` cho các trạng thái: bình thường, có Pinned + Virtual Groups, đang lọc + highlight, rỗng, và lỗi kết nối.

---

## 3. Rủi ro & Biện pháp Giảm thiểu

| Rủi ro | Mức độ | Giảm thiểu |
| :--- | :---: | :--- |
| Sinh SQL nguy hiểm (`Drop`/`Truncate`/`Empty`/`Rename`) chạy nhầm trên Production | **P0** | Không thực thi trực tiếp im lặng; luôn đi qua SQL Preview + Production Guard + Read-Only check + quoting chuẩn dialect trong `core`. |
| Mở rộng introspection (`storage_bytes`, `indexes`, `comment`) làm chậm tải schema trên database lớn | **P1** | Introspection bulk 1–2 query thay vì N+1 query theo từng bảng; nếu query nặng thì lazy-load khi mở rộng bảng hoặc khi người dùng bật chế độ hiển thị `size`. |
| Multi-select / phím tắt trong sidebar xung đột với SQL Editor (`Cmd+C`, `Delete`, `F2`) | **P1** | Chỉ xử lý phím tắt sidebar khi `tree_focus.is_focused(window)` và không có modal/input nào đang chiếm focus. |
| `sidebar_view.rs` phình to thành god file (hiện đã 828 dòng) | **P2** | Tách module ngay từ Đợt 1: `sidebar_menu.rs`, `sidebar_pins.rs`, `sidebar_filter.rs`, `sidebar_peek.rs`, `sidebar_vgroups.rs`, giữ mỗi file gọn dưới ngưỡng clean-code. |

---

## 4. Các Mục Loại trừ Khỏi Phạm vi (Out of Scope)
- Hỗ trợ đặc thù cho MongoDB, Elasticsearch/EasySearch, Neo4j, NebulaGraph, VictoriaMetrics, HBase (DB Pro không có driver cho các engine này).
- Hệ thống plugin mở rộng menu của DBX (`appendPluginTableMenuItems`).
- Kéo-thả tên bảng từ sidebar vào SQL Editor (sẽ đánh giá riêng nếu `gpui-kit` cung cấp drag-drop target ổn định cho `EditorState`; hiện ưu tiên `Insert Name` và `Cmd+Click` / double-click).
