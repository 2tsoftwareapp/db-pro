# Audit từng màn hình — UI/UX, hiệu năng, code (SHA 6e1e6031)

Nguồn: 23 agent Codex (22 màn hình + 1 so sánh chéo), chỉ đọc. Ảnh 1440×900, dark và light, dữ liệu
SQLite mẫu. Không đo hiệu năng; chưa có ảnh trạng thái PostgreSQL. Tổng: 0 P0, 37 P1, 236 P2.
Chỉ các mục trong "Đã đối chiếu code" được kiểm chứng lại; phần còn lại là phát hiện của agent.

## Đã đối chiếu code (chưa tái hiện runtime)

1. Restore PostgreSQL/SQLite thành công vẫn treo "Restoring database…": `runtime/src/worker/backup.rs` phát
   `OperationProgress`, gpui-app không xử lý sự kiện này, `backup.rs` chỉ chờ `OperationCompleted`.
2. "Drop policy…" lấy schema/table từ ô nhập, không từ hàng đã inspect: `security/rls_actions.rs:69`.
3. Apply filter chỉ chặn khi đang ghi, tải lại trang huỷ bản nháp ô: `table_data_filter.rs:223`,
   `table_data_preview.rs` → `reset_selection` → `cancel_edit`.
4. Export của Saved Task giới hạn 1.000 dòng, thông báo không nói bị cắt: `saved_tasks/plan.rs:15`, `export.rs:66`.
5. Sort kết quả không xoá ô đang chọn: `results_view.rs` `set_sort`/`perform_sort`.
6. Snapshot compare: khoá ghép nối bằng U+001F (ca biên, mức thực tế là P2); header CSV trùng không bị chặn.
7. Một phần: MongoDB `select_collection` đổi collection khi kết quả cũ còn đó (`mongodb_workbench.rs:150`);
   đường ghi chưa được đối chiếu.

## Bị bác

- "Hai nút chính mất nhãn ở Light" (connections) và "nút Save mất nhãn ở Light" (connection editor):
  ảnh gốc cho thấy nhãn đọc rõ. Có thể do agent xem ảnh bị thu nhỏ (chưa kiểm chứng).

## Điểm từng màn (do agent chấm, /10)

| Màn hình | Hiệu năng | Sạch code | UI/UX | P1 | P2 |
|---|---|---|---|---|---|
| connections | 6 | 6 | 5 | 2 | 12 |
| connection-editor | 7 | 7 | 6 | 2 | 10 |
| shell | 6 | 7 | 7 | 0 | 14 |
| query | 6 | 6 | 7 | 3 | 10 |
| table-data | 6 | 7 | 7 | 1 | 12 |
| er-diagram | 5 | 6 | 7 | 1 | 12 |
| query-builder | 6 | 7 | 6 | 1 | 9 |
| files | 5 | 5 | 6 | 1 | 11 |
| agent | 5 | 6 | 6 | 0 | 12 |
| monitoring | 5 | 6 | 6 | 3 | 9 |
| security | 5 | 6 | 5 | 1 | 9 |
| server | 5 | 6 | 6 | 1 | 11 |
| objects | 6 | 7 | 6 | 2 | 10 |
| backup | 8 | 7 | 5 | 2 | 8 |
| schema-compare | 6 | 6 | 6 | 1 | 12 |
| snapshots | 4 | 6 | 6 | 3 | 10 |
| data-tools | 5 | 5 | 6 | 3 | 11 |
| saved-tasks | 5 | 6 | 6 | 1 | 13 |
| test-check | 5 | 5 | 6 | 5 | 9 |
| settings | 6 | 6 | 7 | 2 | 10 |
| palette-notifications | 6 | 6 | 6 | 0 | 13 |
| mongodb | 6 | 5 | 5 | 2 | 9 |

## Mẫu lặp lại

- Render làm việc thừa: clone/lọc/định dạng lại mỗi lượt; gõ một ký tự render lại cả panel.
- Danh sách không ảo hoá: monitoring, security, mongodb, files, saved tasks, test check, snapshots.
- I/O đồng bộ trên luồng UI: test check, snapshots, saved tasks, data tools export, files, settings import.
- Trạng thái cũ sau khi đổi lựa chọn hoặc tải lại: mongodb, RLS, query builder, server, monitoring, snapshots.
- UI lệch chuẩn: header, lề, empty/unsupported state, form kéo hết chiều rộng.

## Nhất quán và thứ tự đề xuất

Ba component: `PanelFrame`, `PanelState`, `FormSection`; bốn token `panel_inset`, `panel_gap`,
`section_gap`, `form_max_width` (760px). Chi tiết: báo cáo `23-consistency` trong `~/.codex-accounts/logs/`.

1. Sửa lỗi đúng/sai dữ liệu (mục đã đối chiếu 1–5), mỗi lỗi một test.
2. Dựng `PanelFrame`/`PanelState`/`FormSection`, chuyển Security → Objects → Server trước, rồi các màn còn lại.
3. Hiệu năng: đo trước (chuyển màn, sidebar 10k object, pan ER, grid lớn, import CSV), rồi sửa I/O trên luồng UI.

"Mượt hơn app hiện tại" chỉ khẳng định được sau khi đo cùng máy, cùng dữ liệu, cùng thao tác.

## Phụ lục: toàn bộ phát hiện

### connections

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc3-01-connections.last.md`

- P2 · Sidebar dựng cả những dòng ngoài vùng nhìn
- P2 · Chuẩn bị menu và tooltip trước khi người dùng cần
- P2 · Clone toàn bộ keymap để lấy một phím tắt
- P2 · Tạo scratch đồng bộ trên luồng UI
- P1 · Xác nhận xóa dùng điều kiện đã cũ
- P2 · Khởi tạo ô lọc không có giao diện sử dụng
- P2 · Hai danh mục driver đã lệch nhau
- P2 · Hai nơi chuyển `MenuEntry` thành `PopupMenuItem`
- P2 · Hàm nhãn kết nối chỉ còn caller trong test
- P1 · Hai nút chính mất nhãn trong ảnh light
- P2 · Phụ đề hộp thoại Plugins chạm mép phải, nút X không thấy trong ảnh
- P2 · Đang tải và lọc không khớp đều để trống vùng danh sách
- P2 · Dòng kết nối ở sidebar và thẻ driver thiếu đường thao tác bàn phím
- P2 · Lý do từ chối xóa workspace đang mở bị ẩn

### connection-editor

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc4-02-connection-editor.last.md`

- P2 · Sao chép cả editor mỗi lần shell render
- P2 · Dựng lại draft nhiều lần trong một lượt render
- P2 · Lọc và chia nhóm driver lặp lại
- P2 · Kiểm tra tệp SQLite đồng bộ trên luồng UI
- P2 · Fill fields áp dụng cùng một URI hai lần
- P2 · Apply schema filter báo thành công trước khi ghi xong
- P2 · Helper nhãn nút trùng với màn Welcome
- P1 · Mở lại Edit URI có thể lưu nhầm endpoint
- P1 · Nút Save gần như mất nhãn ở Light
- P2 · Catalog trống khi tìm không khớp
- P2 · Chip lọc và ô chọn màu thiếu thao tác bàn phím
- P2 · Thao tác sửa lỗi luôn trỏ về Host

### shell

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc6-03-shell.last.md`

- P2 · Quick Open sao chép toàn bộ SQL và đường dẫn mỗi lần shell render
- P2 · Explorer đã ảo hóa hàng hiển thị nhưng vẫn dựng lại toàn bộ mô hình cây
- P2 · Danh sách nguồn đã lưu dựng tất cả hàng và sao chép dữ liệu cả khi menu đóng
- P2 · Status bar đếm lại đối tượng dù chỉ vị trí con trỏ thay đổi
- P2 · Mở scratch đọc tệp đồng bộ trong callback giao diện
- P2 · `ConnectionWorkspace.sidebar_collapsed` chỉ được ghi
- P2 · Hai nơi dựng cùng một menu kết nối
- P2 · Status bar nhận diện truy vấn đang chạy bằng câu văn
- P2 · Explorer hiển thị cùng một lỗi schema ở hai chỗ
- P2 · Menu báo “Up to date” ngay khi bấm kiểm tra phiên bản
- P2 · Explorer màn hình chào để trống vùng kết quả khi tải hoặc lọc không khớp
- P2 · Hàng kết nối lưu sẵn thiếu đường tương tác bàn phím ngay trong danh sách
- P2 · Tab tài liệu đang mở khó nhận ra hơn ở dark mode
- P2 · Tên kết nối lặp và bị cắt ngay trong Explorer

### query

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc7-04-query.last.md`

- P2 · Bộ lọc cấp phát lại chuỗi cho từng ô được xét
- P2 · Mỗi lần render đều dò lại tham số SQL
- P2 · Biểu đồ dựng lại toàn bộ dữ liệu trước khi lấy Top N
- P2 · Dải kết quả quét lại danh sách cho mỗi tab
- P2 · Mở query đã lưu đọc tệp tham số đồng bộ trên luồng UI
- P1 · Hai đường xác định kết quả đang chọn có thể sao chép nhầm dữ liệu
- P1 · Bộ so sánh có thể tạo thứ tự vòng
- P2 · Query grid và Table Data lặp phần trình bày tiêu đề và ô thời gian
- P1 · Sắp xếp có thể đổi bản ghi người dùng đang xem
- P2 · Tab kết quả có thể bị cắt khỏi vùng thao tác
- P2 · Gợi ý bàn phím giữ phím mặc định sau khi người dùng đổi binding
- P2 · Grid rỗng thiếu hướng xử lý ngay trong vùng dữ liệu
- P2 · Gutter của statement lens lấy chiều rộng trên toàn bộ editor

### table-data

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc3-05-table-data.last.md`

- P2 · Mở trình sửa ô dựng lại cả trang
- P2 · Quick search sao chép và chuyển chữ thường khi gõ
- P2 · DDL dựng lại chuỗi SQL khi tài liệu giữ nguyên
- P2 · Mở Review khiến render tái tạo danh sách mutation
- P2 · Record quét cả trang để đánh dấu một bản ghi
- P2 · Profile giữ hai đường dựng cùng dữ liệu
- P2 · Delegate lưu chuỗi tìm kiếm chỉ dùng trong một lần gọi
- P2 · Data và Record lặp logic chọn giá trị
- P1 · Apply có thể hủy âm thầm bản nháp trong ô
- P2 · Tìm cục bộ trả về 0 kết quả theo hai cách khó hiểu
- P2 · Ví dụ `WHERE` dùng cột không có trong bảng mẫu
- P2 · Phím chỉnh sửa có thể tác động lên grid đang ẩn
- P2 · Record dành chiều rộng cho metadata trước ô Value

### er-diagram

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc6-06-er-diagram.last.md`

- P2 · Dựng lại bố cục khi chỉ di chuyển khung nhìn
- P2 · Vẽ lưới chấm ngoài khung nhìn
- P2 · Mở rộng bảng là dựng toàn bộ hàng cột
- P2 · Tính lại bộ lọc khi nội dung ô tìm kiếm giữ nguyên
- P2 · Import bố cục cũ nằm trên đường khởi động
- P2 · Hai hằng số điều khiển cùng giới hạn 5 cột
- P2 · Lưu bố cục có hai đường cập nhật trạng thái
- P2 · Khóa mở rộng có thể trùng giữa hai bảng
- P1 · Cardinality trên canvas có thể sai
- P2 · Hai hướng FK chồng dấu ở mép `orders`
- P2 · Vị trí ô lọc gợi ý nó lọc cả sơ đồ
- P2 · Mở rộng thẻ làm sai hình học đường nối
- P2 · Luồng mở cột và inspector thiếu điểm focus bàn phím

### query-builder

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc4-07-query-builder.last.md`

- P2 · Dựng toàn bộ danh sách, dò lại từng checkbox
- P2 · Gõ một ký tự làm render lại cả panel
- P2 · Dò cùng lựa chọn catalog hai lần
- P2 · Nhãn mệnh đề có nhiều nơi định dạng
- P2 · Đường FK tự dựng JOIN và tạo nhãn catalog rồi bỏ
- P1 · Kết quả cũ nằm dưới tham số của bản nháp mới
- P2 · Thao tác chính khuất dưới vùng cuộn
- P2 · Chọn bảng JOIN trong nhóm mang tên FROM
- P2 · Ô aggregate cắt mất lựa chọn ngay ở 1440×900
- P2 · Trạng thái tải lần đầu vẫn bày toàn bộ form

### files

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc7-08-files.last.md`

- P2 · Đọc đĩa và sắp xếp lại scratch khi render
- P2 · Quick Open dựng lại danh sách dù workspace chưa đổi
- P2 · Cây tệp, kết quả Search và Git status dựng cả hàng ngoài vùng nhìn
- P2 · Preview Git cắt sau khi đã thu toàn bộ stdout
- P2 · Status bar tra `.git/HEAD` đồng bộ khi thiếu tên nhánh đã lưu
- P1 · Quick Open gửi đường dẫn tuyệt đối vào API nhận đường dẫn tương đối
- P2 · Tạo scratch có thể trả về tệp cũ hoặc báo thành công giả
- P2 · Hai view lặp logic scratch và cho kết quả khác nhau
- P2 · Trạng thái chưa gắn thư mục đẩy thao tác scratch xuống thấp
- P2 · Ô Search chưa nối Enter với thao tác tìm
- P2 · Kết quả Search hiện số dòng nhưng mở tệp mà không truyền vị trí
- P2 · Refresh Git làm mất ngữ cảnh đang xem

### agent

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc4-09-agent.last.md`

- P2 · Dựng lại toàn bộ hội thoại khi stream
- P2 · Gõ prompt làm cả panel cập nhật
- P2 · Sao chép đề xuất trước khi kiểm tra draft đã tồn tại
- P2 · Tách câu SQL nhiều lần trong cùng lượt render
- P2 · Nhánh áp bản vá vào tab hiện tại không có đường gọi từ UI
- P2 · Hai nơi kiểm tra cùng một đích xác nhận
- P2 · Hai hàm dựng cùng một kiểu card Agent
- P2 · Bước thiết lập API key bị phân tán
- P2 · Phản hồi mới có thể nằm ngoài vùng nhìn (chưa kiểm chứng)
- P2 · Hoạt động công cụ lệch khỏi thứ tự hội thoại
- P2 · Send có thể sáng dù prompt rỗng, và composer thiếu phím gửi riêng
- P2 · Lỗi cấu hình cũ vẫn có thể hiện sau khi thử lại thành công

### monitoring

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc6-10-monitoring.last.md`

- P2 · Dựng mọi hàng ngoài vùng nhìn thấy
- P2 · Tính lại blocking chain khi snapshot chưa đổi
- P2 · Lọc và định dạng SQL lặp lại trong render
- P1 · Có thể mất lượt làm mới sau thao tác
- P1 · Δ Top queries có thể lấy nhầm số liệu của role hoặc database khác
- P2 · Giữ trùng dữ liệu workload và sao chép snapshot cũ
- P2 · Hai màn có hàm định dạng byte giống hệt nhau
- P1 · Lỗi đọc lock vẫn cho kết luận “No session is currently waiting”
- P2 · Màn SQLite dùng nhãn và thẻ dành cho PostgreSQL
- P2 · Tiêu đề cùng cấp có hai kiểu phân cấp thị giác
- P2 · Maintenance chỉ báo mục tiêu không hợp lệ sau click
- P2 · Xác nhận thao tác mở ngoài vùng người dùng đang cuộn

### security

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc3-11-security.last.md`

- P2 · Dựng toàn bộ danh sách trong vùng cuộn
- P2 · Gõ vào form làm cả panel render lại
- P2 · Tái chọn cùng role gửi lại ba truy vấn
- P2 · Hai nơi dựng câu `GRANT`
- P2 · Các khối trạng thái rỗng vẫn chiếm khoảng cách
- P2 · Module `rls_plan` chỉ chuyển tiếp import
- P1 · Hàng policy có thể mở xác nhận cho bảng khác
- P2 · SQLite lặp ba lần cùng một giới hạn
- P2 · Xác nhận xuất hiện ngoài vùng đang thao tác
- P2 · Lỗi tải mất ngữ cảnh của mục bị lỗi

### server

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc4-12-server.last.md`

- P2 · Mỗi lần gõ dựng lại cả Settings và Audit
- P2 · Settings lọc và dựng trước cả các dòng ngoài vùng nhìn
- P2 · Preview audit xử lý toàn bộ chuỗi trước khi cắt
- P2 · Mã hóa CSV giữ luồng UI trước khi mở hộp thoại
- P1 · Hai luồng tải và sửa Settings có thể để lại snapshot cũ
- P2 · Nhãn phụ và hàng loading có hai bản gần như giống nhau
- P2 · Ba màn lặp quy trình chọn đích và ghi tệp
- P2 · Trạng thái SQLite có hai điểm nhấn nhưng thiếu thao tác tại chỗ
- P2 · Audit báo bộ lọc không có kết quả khi nguồn log chưa khả dụng
- P2 · Lỗi `SET`/`RESET` xuất hiện xa dòng đang thao tác
- P2 · Trình sửa Settings thiếu luồng bàn phím trực tiếp
- P2 · Các dòng Settings dùng chung ID nhãn trong cây trợ năng

### objects

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc7-13-objects.last.md`

- P2 · Gõ vào form làm render lại cả panel
- P2 · Cuộn theo vùng nhìn, nhưng dựng toàn bộ số dòng trong giới hạn
- P2 · Chi tiết dài được định dạng lại mỗi lần render
- P2 · Giới hạn render vẫn sao chép toàn bộ inventory khi nhận kết quả
- P2 · Ba bản sao của khung tải inventory
- P2 · Hai hàm cùng trả lời panel có đang sửa DB hay không
- P2 · Khởi tạo cả ba form khi lần đầu mở tab FDW
- P1 · Không thể thao tác với đối tượng ngoài giới hạn danh sách
- P1 · Thông báo thành công có thể đi kèm danh sách cũ (chưa kiểm chứng)
- P2 · Trạng thái SQLite lặp thông báo và giữ điều khiển không có tác dụng
- P2 · Các ô có giá trị mặc định thiếu nhãn cố định
- P2 · Xác nhận Create và Drop dùng cùng kiểu nút nguy hiểm

### backup

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc6-14-backup.last.md`

- P2 · Tính lại chuỗi và capability trong mỗi lượt render
- P2 · Dựng hai vùng rỗng khi chờ thao tác
- P2 · `ensure_loaded` là lời gọi rỗng
- P2 · Hai màn hình giữ cùng bảng ánh xạ driver
- P2 · Điều kiện khóa biểu mẫu được sao chép
- P1 · Khôi phục thành công vẫn hiện “Restoring database…”
- P1 · Luồng SQLite yêu cầu ngắt kết nối rồi đóng luôn màn hình cần dùng
- P2 · Hộp chọn tệp SQLite mặc định theo định dạng PostgreSQL
- P2 · Xác nhận ghi đè thiếu thao tác hủy bằng `Esc` tại panel
- P2 · Hai nút cùng hàng lệch chiều cao

### schema-compare

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc3-15-schema-compare.last.md`

- P2 · Lọc và đếm lại trên mỗi lần render
- P2 · Các danh sách phụ dựng toàn bộ phần tử
- P2 · SQL được ghép lại trong render
- P2 · So sánh schema và tạo báo cáo đồng bộ trên luồng UI
- P1 · Kế hoạch “Restore snapshot” bỏ qua khác biệt index
- P2 · Quy tắc scope có hai bản
- P2 · Tiêu đề section được dựng trùng với Snapshot Compare
- P2 · Báo cáo Markdown còn tên FerroDB
- P2 · Nút nổi bật nhất chưa dùng được
- P2 · Đường dẫn và UUID lấn phần tiêu đề
- P2 · Trạng thái thiếu đích chỉ cho tải lại
- P2 · Hàng diff thiếu đường thao tác bằng bàn phím trong mã
- P2 · Thông báo rỗng dễ bị hiểu là mẫu không có thay đổi

### snapshots

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc6-16-snapshots.last.md`

- P2 · Mở thư viện đọc toàn bộ snapshot ngay trong render
- P2 · Các nút xử lý dữ liệu đồng bộ trên luồng UI
- P2 · Danh sách dựng cả các hàng ngoài vùng nhìn
- P2 · Preview kiểm tra khóa hai lần mỗi lượt render
- P1 · Khóa ghép có thể ghép nhầm hai hàng
- P1 · Header CSV trùng tên có thể che mất thay đổi
- P1 · Nạp lỗi vẫn cho lưu preview cũ
- P2 · Lỗi tệp bị nuốt ở hai đường xử lý thư viện
- P2 · Bước hiện tại thiếu phân cấp thị giác
- P2 · Trạng thái trống tách khỏi hành động nhập
- P2 · Hàng diff chỉ khai báo thao tác bấm chuột
- P2 · Nút thùng rác xóa ngay tệp snapshot
- P2 · `Back / refine` thiếu nút để trở lại preflight

### data-tools

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc4-17-data-tools.last.md`

- P2 · Dựng lại toàn bộ SQL ở mỗi lượt render Review
- P2 · Hoàn tất export thực hiện cả CPU lẫn I/O đồng bộ trên luồng UI
- P2 · Kiểm tra giới hạn CSV sau khi đã đọc hoặc parse hết
- P2 · Mapping và danh sách đích dựng toàn bộ phần tử, kể cả ngoài vùng nhìn
- P2 · Preview export giới hạn theo dòng nhưng vẫn sao chép chuỗi dài khi render
- P1 · Metadata và SQL có thể trỏ tới hai bảng khác nhau
- P1 · Kiểm tra CSV và SQL dùng quy tắc khác nhau cho ô rỗng
- P1 · Export có thể báo lưu thành công dù giới hạn quyền tệp thất bại
- P2 · Quét cờ cắt dữ liệu hai lần và bỏ kết quả lần thứ hai
- P2 · Copy và masking khó tìm từ đầu trang
- P2 · Bước đầu import phát tín hiệu có thể đi tiếp khi dữ liệu còn trống
- P2 · Cảnh báo ghi xuất hiện trước khi có nội dung để duyệt
- P2 · Tải danh sách đích copy có thể thất bại mà không có phản hồi tại chỗ
- P2 · Preview giữ kết quả cũ khi đổi chế độ masking

### saved-tasks

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc7-18-saved-tasks.last.md`

- P2 · Danh sách dựng cả các thẻ ngoài vùng nhìn
- P2 · Render thẻ thực hiện cả công việc chuẩn bị chạy
- P2 · Lưu tác vụ và lịch sử chặn luồng UI
- P2 · Kết quả export được mã hóa và ghi file ngay trong callback UI
- P2 · Scheduler clone store cả khi chưa có lịch đến hạn
- P2 · Nhân bản kế thừa lần chạy của tác vụ gốc
- P2 · Kiểm tra cảnh báo lịch bằng một bản nháp giả
- P2 · Trạng thái hủy bị gộp vào lỗi chạy
- P2 · Re-export chỉ phục vụ test dùng `allow(unused_imports)`
- P1 · Export có thể tạo file thiếu dòng mà vẫn báo thành công
- P2 · Luồng tạo tác vụ đầu tiên thiếu điểm vào bằng bàn phím
- P2 · Thẻ mẫu quảng bá tùy chọn mà biểu mẫu không có
- P2 · Tìm kiếm không có kết quả lại hiện lời mời tạo tác vụ đầu tiên
- P2 · Kết nối chưa tải xong có thể bị báo là đã mất

### test-check

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc3-19-test-check.last.md`

- P2 · Đọc và phân tích JSON đồng bộ khi mở màn hình
- P2 · Lưu hoặc xóa một check ghi lại cả kho trên luồng UI
- P2 · Dựng cả danh sách khi render
- P2 · Render biểu mẫu vẫn sao chép SQL khi SQL giữ nguyên
- P2 · Dựng lại JSON preview khi render
- P1 · Hai workspace có thể ghi đè check của nhau
- P1 · So sánh timestamp theo chuỗi
- P1 · Kết quả nhiều cột vẫn có thể `PASS`
- P2 · Lưu cùng một ID ở hai nơi
- P2 · Trạng thái rỗng thiếu phân cấp
- P1 · Nội dung dài có thể bị cắt cùng nút lưu (chưa kiểm chứng)
- P1 · Lỗi ghi vẫn đóng trình sửa
- P2 · Xóa ngay khi bấm
- P2 · Nút xoay vòng che các lựa chọn

### settings

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc6-20-settings.last.md`

- P2 · Keymap dựng lại bảng xung đột cho từng dòng
- P2 · Mỗi lần render sao chép toàn bộ `Settings`
- P2 · Giải mã hồ sơ nhập chiếm luồng UI
- P2 · Bản xem trước hồ sơ dựng mọi dòng ngoài vùng nhìn thấy
- P1 · Các đường ghi tùy chọn có thể làm mất cập nhật
- P2 · Công tắc Plugins chỉ đổi trạng thái hiển thị
- P2 · Hai biến thể biểu diễn cùng trang General
- P1 · Lưu được phím tắt mà lệnh khác sẽ nhận trước
- P2 · Tìm kiếm không có kết quả để lại chi tiết gây hiểu nhầm
- P2 · Chọn Edit chưa đưa focus vào ô ghi phím
- P2 · Bản xem trước có thể hiện lại sau khi bấm Cancel
- P2 · Breadcrumb và tiêu đề thẻ lặp tên trang

### palette-notifications

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc7-21-palette-notifications.last.md`

- P2 · Quick Open xếp hạng lại dù đầu vào chưa đổi
- P2 · Cache hit vẫn sao chép toàn bộ SQL của các tab
- P2 · Commands dựng lại danh mục và phím tắt
- P2 · Chuông đóng vẫn clone nhật ký, bảng mở dựng toàn bộ danh sách
- P2 · Kiểm tra crash report thực hiện I/O đồng bộ lúc tạo cửa sổ
- P2 · Cache tab được ghi nhưng luồng tìm kiếm không đọc
- P2 · ID lệnh được ánh xạ hai lần, với mặc định khác nhau
- P2 · Quy tắc đánh dấu đã đọc khi ghi thông báo bị lặp
- P2 · Tiền tố `>` giữ palette ở kết quả lệnh sau khi đổi scope
- P2 · Commands quảng cáo phím Tab đổi scope nhưng chặn phím mà không đổi scope
- P2 · Popover che chính nút chuông đã mở nó
- P2 · `Mark all read` vẫn bật sau khi mở bảng đã đánh dấu toàn bộ
- P2 · Đường dẫn SQLite dài chiếm hàng nhưng phần phân biệt bị cắt

### mongodb

Báo cáo đầy đủ: `~/.codex-accounts/logs/20270102-181240-acc4-22-mongodb.last.md`

- P2 · Dựng toàn bộ danh sách mỗi lần render
- P2 · Sao chép JSON lớn trong đường render
- P2 · Sao chép sâu cả trang trên luồng UI khi nhận kết quả
- P1 · Có thể ghi nhầm collection sau khi đổi lựa chọn
- P1 · Truy vấn đọc có thể làm mất phản hồi của thao tác ghi
- P2 · Bộ lọc mới dùng độ lệch của trang cũ
- P2 · Khó nhận ra collection đang mở
- P2 · Bố cục truy vấn đẩy kết quả xuống thấp
- P2 · JSON khó quét bằng mắt
- P2 · Phản hồi tải và lỗi nằm xa thao tác
- P2 · Thiếu phím chạy truy vấn theo ngữ cảnh
