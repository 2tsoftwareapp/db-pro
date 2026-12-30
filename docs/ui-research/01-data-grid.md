# Quy chuẩn UI/UX — Màn 1: Lưới dữ liệu (xem và sửa bảng)

Ngày 2026-12-31. "data grid" trong yêu cầu được hiểu là **DataGrip**; phần quy chuẩn bảng dữ liệu nói chung nằm ở mục 2.

## Độ tin cậy

- **DBX:** xem ảnh chính thức độ phân giải cao (tối và sáng). Không chạy app.
- **DBeaver, DataGrip:** đọc tài liệu chính thức, xem ảnh minh hoạ trong đó. Ảnh nhỏ, không chạy app.
- **db-pro:** ảnh runtime 1280×800, tối (xem, và đang sửa), cộng tìm kiếm trong code.
- Con số ở mục 2 là **đề xuất của mình** cho db-pro, không phải chuẩn ngành. Kích thước đo từ ảnh là ước lượng.

## 1. Ba sản phẩm làm thế nào

| | DBX | DataGrip | DBeaver |
|---|---|---|---|
| Phía trên lưới | 2 hàng mảnh: tên bảng + công cụ; `WHERE` \| `ORDER BY` + Refresh, thêm dòng, Commit, Rollback | toolbar icon + hàng `WHERE` / `ORDER BY` | ô lọc + nút xoá lọc, lịch sử lùi/tới |
| Header cột | 2 dòng: tên, kiểu nhỏ màu phụ; nút sort và menu lọc | 1 dòng: icon kiểu + tên, lọc, sort | icon kiểu + tên, menu |
| Mật độ dòng | khoảng 26px, khoảng 28 dòng trong cửa sổ ~1500×940 | dày | dày |
| Phân trang | thanh đáy: tổng dòng, thời gian, câu SQL đang chạy, cỡ trang | pager nổi "200 rows" | thanh đáy: fetch size, Calculate total row count |
| Panel phụ | chi tiết ô/cột/dòng mở từ menu chuột phải | value editor, transpose | Value, Calc, Grouping, References (bật khi cần) |
| Chế độ xem | bảng, transpose | Table, Tree, Text, Transpose | Grid, Text, Record, JSON, Chart |
| Chuột phải trên vùng chọn | sort, lọc, chi tiết, copy, sửa hàng loạt, nhân bản, **xoá N dòng** (màu đỏ), export | tương tự | tương tự |
| Ghi thay đổi | Commit / Rollback | Submit, chế độ Tx Auto/Manual | Save / Cancel ở thanh đáy |

Điểm chung: **lưới chiếm gần hết màn hình**, công cụ phụ chỉ hiện khi cần, thao tác trên dữ liệu nằm ở chuột phải và phím tắt.

## 2. Quy chuẩn đề xuất

### Bố cục
1. Lưới chiếm ≥70% chiều cao và ≥75% chiều rộng vùng làm việc ở 1280×800.
2. Tối đa 2 hàng công cụ trên header cột, **không bao giờ rớt dòng**. Thiếu chỗ thì dồn vào menu `⋯`.
3. Panel Inspector **mặc định đóng**, mở khi người dùng yêu cầu, nhớ trạng thái.
4. Một thanh đáy duy nhất: số dòng, thời gian, phân trang, cỡ trang.

### Mật độ và chữ
5. Dòng 26–28px, header 40–44px nếu hai dòng.
6. Giá trị dùng font monospace hoặc chữ số bằng nhau; số canh phải, chữ canh trái, header canh theo dữ liệu.
7. Cột tự rộng theo nội dung (có trần khoảng 320px); cột ngắn không được chiếm 250px.
8. Kiểu dữ liệu là thông tin phụ: nhỏ, màu mờ.

### Màu và trạng thái
9. Đường kẻ mảnh, độ tương phản thấp; phân biệt bằng nền hover/chọn.
10. `NULL` in nghiêng, mờ, khác hẳn chuỗi `"NULL"` và chuỗi rỗng.
11. Sửa / xoá / thêm: nền màu **kèm** dấu hiệu không dựa vào màu (gạch ngang, nhãn, chấm).
12. Có đủ trạng thái đang tải, rỗng ("không có dòng khớp bộ lọc" kèm nút xoá lọc), lỗi (giữ nguyên câu lọc đã gõ).

### Thao tác
13. Bàn phím: mũi tên, Shift chọn vùng, Enter/F2 sửa, Esc huỷ, Tab sang ô kế, ⌘C/⌘V, ⌘S lưu.
14. Sort và lọc ngay từ header; phải rõ là lọc trên server hay chỉ trên dòng đã tải.
15. Ghim cột khoá khi cuộn ngang; kéo đổi độ rộng; ẩn cột.
16. Thao tác phá huỷ: ghi rõ số dòng, có bước xem lại trước khi ghi.

## 3. db-pro so với quy chuẩn

Bảng này chấm bản **trước khi sửa**. Năm việc ở mục 4 đã làm xong sau đó; riêng lọc theo cột hiện
chỉ điền tên cột vào ô WHERE để gõ điều kiện, chưa phải bộ chọn giá trị.

| # | Hạng mục | Kết quả | Ghi chú |
|---|---|---|---|
| 1 | Diện tích lưới | **Chưa đạt** | Inspector rỗng chiếm khoảng 1/4; chỉ thấy 3 trên 5 cột, `total_cents` bị cắt |
| 2 | Toolbar | **Chưa đạt** | Lúc xem, nút Inspector rớt xuống hàng hai. Phía trên header còn: tab đối tượng, toolbar, WHERE |
| 3 | Inspector mặc định đóng | **Chưa đạt** | Mở sẵn, ghi "No row selected" |
| 4 | Thanh đáy | Một phần | Có phân trang và Limit; thêm status bar riêng bên dưới, không có thời gian truy vấn bảng |
| 5 | Mật độ | **Chưa đạt** | Dòng khoảng 32px; khoảng 15 dòng ở 1280×800 |
| 6 | Canh lề, font | Đạt | Số canh phải, font mono |
| 7 | Độ rộng cột | **Chưa đạt** | `#` và các cột số rộng khoảng 130–200px cho giá trị 1–3 ký tự |
| 8 | Kiểu trong header | Một phần | Cùng dòng, cùng cỡ với tên, đẩy cột rộng ra |
| 9 | Đường kẻ | Đạt | |
| 10 | NULL | Chưa kiểm trên ảnh | Code có kiểu in nghiêng |
| 11 | Trạng thái sửa | **Đạt, là điểm mạnh** | Nhãn Modified/Deleted/New, gạch ngang, danh sách staged, bước Review |
| 12 | Loading/rỗng/lỗi | Chưa kiểm | |
| 13 | Bàn phím | Chưa kiểm | |
| 14 | Sort/lọc | Một phần | Có WHERE/ORDER BY, sort header; không thấy lọc theo cột ngay trên header; "Search loaded rows" nói rõ phạm vi |
| 15 | Ghim cột | **Thiếu** | Không tìm thấy ghim cột trong code; kéo đổi độ rộng và ẩn cột đã có |
| 16 | Phá huỷ an toàn | Đạt | Staged, không ghi ngay |

Ngoài bảng trên: nhãn `Insert One / Update One / Delete One` dài và lặp với chuột phải; cột `State` chỉ hiện khi đang sửa làm cả lưới dịch ngang.

## 4. Thứ tự sửa đề xuất

1. Inspector mặc định đóng (tác dụng lớn nhất, sửa nhỏ).
2. Toolbar một hàng: giữ Save/Revert, thêm dòng, Refresh, Export; phần còn lại vào `⋯`.
3. Dòng 28px, cột tự co theo nội dung, kiểu dữ liệu nhỏ và mờ.
4. Bỏ cột `State` riêng, đánh dấu ngay trên cột `#`.
5. Ghim cột khoá, lọc theo cột trên header.

## Nguồn

- DBeaver: https://dbeaver.com/docs/dbeaver/Data-Editor/
- DataGrip: https://www.jetbrains.com/help/datagrip/data-editor-and-viewer.html
- DBX: https://github.com/t8y2/dbx , ảnh https://dl.dbxio.com/assets/screenshot-dark.png và screenshot-grid.png
- Canh lề, header, mật độ: https://eui.elastic.co/docs/components/tables/layout-guidelines/ , https://data.europa.eu/apps/data-visualisation-guide/table-design-scannability
