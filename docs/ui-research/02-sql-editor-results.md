# Màn 2: SQL editor và kết quả

Ngày: 2026-12-31. So sánh DBX, DataGrip, DBeaver với `db-pro-gpui` (main `cc875bef`).

Cách kiểm: đọc tài liệu chính thức của ba công cụ (không chạy chúng); với db-pro chụp và bấm thử
bản release trên SQLite mẫu, 1280×800, dark. Ô nào tài liệu không nói thì ghi "không thấy nói",
không suy đoán. Trang DBX chỉ là README nên mức chi tiết thấp.

## 1. Ba công cụ làm gì

| Hạng mục | DataGrip | DBeaver | DBX |
|---|---|---|---|
| Chạy câu hiện tại | Ctrl+Enter; nhiều câu thì hỏi chạy một hay tất cả; tô sáng câu sẽ chạy | Ctrl+Enter câu ở con trỏ hoặc vùng chọn; Alt+X cả script | Cmd+Enter, chạy vùng chọn |
| Huỷ | Nút Cancel Running Statements và icon ở gutter; bấm lần hai cảnh báo terminate | Không thấy nói (có timeout theo giây) | Không thấy nói |
| Lỗi | Không thấy nói | Icon lỗi bên trái dòng, hover xem danh sách và tô đúng chỗ | Không thấy nói (AI sửa lỗi) |
| Tab kết quả | Mặc định dùng lại một tab; tuỳ chọn mỗi query một tab; đặt tên bằng comment; ghim | Tên theo bảng chính (`Album`, join là `Album(+)`), đặt tên bằng comment, ghim, tách cửa sổ | Không thấy nói |
| Từ kết quả về SQL | Nút xem câu đã sinh ra kết quả và tô nó trong editor | Không thấy nói | Không thấy nói |
| Bố cục | Kết quả ở tool window, trong editor, hoặc Services | Ẩn/phóng to kết quả bằng phím; chia ngang hoặc dọc | Không thấy nói |
| Lịch sử | Ctrl+Alt+E, gõ để lọc, double-click dán lại | Không thấy nói | Lịch sử lưu lại, khôi phục tab |
| An toàn | — | Hỏi lại trước `DROP TABLE` / `DROP SCHEMA` | Hỏi lại trước thao tác phá huỷ |

## 2. Quy chuẩn đề xuất

**Bố cục**
1. Editor và kết quả chia dọc, kéo được. Kết quả chưa có gì thì editor được phần lớn chiều cao;
   có kết quả thì kết quả chiếm ít nhất 45%.
2. Một phím ẩn/hiện kết quả, một phím phóng to kết quả.
3. Toolbar một hàng: chạy, huỷ (chỉ khi đang chạy), schema/limit; phần hiếm dùng vào `⋯`.

**Chạy**
4. Luôn thấy được câu nào sẽ chạy (tô nền hoặc khung) trước khi bấm phím.
5. Cmd+Enter chạy câu ở con trỏ; phím khác chạy cả script.
6. Đang chạy: đồng hồ thời gian và nút dừng ở ngay câu đó.
7. Chạy xong: số dòng và thời gian hiện ở **một** chỗ cố định.

**Lỗi**
8. Gạch chân đúng từ sai trong editor, không chỉ báo ở khung dưới.
9. Khung lỗi: thông báo gốc của server, gợi ý, nút sửa; không lặp tiền tố, không để mã nội bộ lên
   chỗ nổi nhất.
10. Một câu lỗi trong script không che kết quả của câu đã chạy được.

**Kết quả**
11. Tab đặt theo tên bảng hoặc comment `-- title:`, không chỉ đánh số.
12. Lưới kết quả theo cùng quy chuẩn lưới ở [màn 1](01-data-grid.md): dòng 28px, cột theo nội dung,
    kiểu nhỏ và mờ, không có cột trang trí.
13. Có đường từ tab kết quả về câu SQL sinh ra nó.
14. Thanh đáy nói rõ kết quả bị cắt bởi limit hay đã đủ.

## 3. db-pro so với quy chuẩn

| # | Hạng mục | Kết quả | Ghi chú |
|---|---|---|---|
| 1 | Chia editor/kết quả | Một phần | 1280×800: editor khoảng 350px cho một câu, kết quả khoảng 40% |
| 2 | Phím ẩn/phóng to kết quả | Chưa kiểm | |
| 3 | Toolbar | Đạt | Một hàng; có `⋯` |
| 4 | Thấy câu sẽ chạy | **Đạt, là điểm mạnh** | Khung quanh câu hiện tại, nút Run riêng từng câu |
| 5 | Phím chạy | Đạt | Cmd+Enter / Shift+Cmd+Enter, ghi ngay trên nút |
| 6 | Đang chạy | Đạt theo code, chưa thấy trên app | "Running · thời gian" và nút Stop cạnh câu |
| 7 | Số dòng, thời gian | **Chưa đạt** | Lặp ở bốn chỗ: toolbar, cạnh câu, tab kết quả, status bar |
| 8 | Gạch chân chỗ lỗi | **Chưa đạt** | `FROM ordes` không có gạch chân; chỉ có chữ "Error" bên phải dòng |
| 9 | Khung lỗi | Một phần | Gợi ý "orders" và Apply Fix rất tốt; chip `QUERY_FAILED` và "query failed:" thừa |
| 10 | Lỗi giữa script | Đạt | Tab Errors và Result 1 của câu trước cùng tồn tại |
| 11 | Tên tab | Một phần | `Result 1 §1 · 6 rows`, không có tên bảng |
| 12 | Lưới kết quả | **Chưa đạt** | Dòng cao hơn lưới bảng; cột icon mắt ở mọi dòng; cột số giãn rộng; kiểu cùng cỡ tên cột; lệch hẳn với lưới bảng vừa sửa |
| 13 | Từ kết quả về câu SQL | Một phần | Có số `§1`; chưa thử bấm vào có nhảy tới câu không |
| 14 | Báo bị cắt bởi limit | Chưa kiểm | |

Điểm db-pro đang hơn: chạy và thử lại từng câu, gợi ý tên gần đúng kèm Apply Fix, nhật ký
Messages theo từng câu, Explain Plan, lọc dòng đang hiển thị, ghim kết quả.

## 4. Thứ tự sửa đề xuất

1. Đưa lưới kết quả về cùng chuẩn lưới bảng (tác dụng nhìn thấy lớn nhất).
2. Gạch chân từ sai trong editor khi server báo tên không tồn tại.
3. Bỏ số dòng/thời gian lặp: giữ cạnh câu và trên tab, bỏ ở toolbar.
4. Dọn khung lỗi: bỏ "query failed:" và đưa mã lỗi xuống nhỏ.
5. Đặt tên tab kết quả theo bảng.

## 5. Chưa kiểm

Autocomplete, huỷ query chạy lâu, kết quả lớn, lịch sử, Explain, light mode, 1440×900,
PostgreSQL. Việc lưới kết quả có bị "bấm lại ô thì chọn cả hàng" như lưới bảng trước đây cũng chưa thử.

## Nguồn

- DataGrip: https://www.jetbrains.com/help/datagrip/run-a-query.html ,
  https://www.jetbrains.com/help/datagrip/viewing-query-results.html
- DBeaver: https://dbeaver.com/docs/dbeaver/SQL-Editor/ , https://dbeaver.com/docs/dbeaver/SQL-Execution/
- DBX: https://github.com/t8y2/dbx
