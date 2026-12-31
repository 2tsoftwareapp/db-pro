# Màn 3: Database Explorer (cây đối tượng bên trái)

Ngày 2026-12-31. Ảnh hiện trạng chụp từ bản build tại `cc875bef`, SQLite mẫu, cửa sổ 1280×800.

## 1. Ba công cụ tham chiếu làm gì

Chỉ ghi điều tài liệu công khai có nói. "Không nêu" nghĩa là trang đã đọc không đề cập.

| Hành vi | DataGrip | DBeaver | DBX (README) |
|---|---|---|---|
| Click / double-click vào bảng | Không nêu (F4 mở dữ liệu) | Click mở; double-click cấu hình được (mở hoặc bung) | Không nêu |
| Tìm trong cây | Gõ trực tiếp trên cây là tìm; lọc theo loại | Ô lọc phía trên, có `*` | Có ô tìm |
| Lọc đang bật | Chấm xanh trên nút lọc | Nút có `…` sau tên | Không nêu |
| Metadata cạnh nút | Comment, icon PK/FK/index | Tuỳ chọn: comment, kích thước, kiểu cột, số con | Không nêu |
| Kéo vào editor | Không nêu | Kéo đối tượng vào editor chèn tên | Không nêu |
| Ghim | Bookmark | Thư mục, bookmark | Có ghim |

Nguồn: [DataGrip](https://www.jetbrains.com/help/datagrip/database-explorer.html),
[DBeaver Navigator](https://dbeaver.com/docs/dbeaver/Database-Navigator/),
[DBeaver filter](https://dbeaver.com/docs/dbeaver/Filter-Database-Objects/),
[DBX](https://github.com/t8y2/dbx).

## 2. Quy chuẩn dùng để chấm

Đây là đánh giá thiết kế của báo cáo này, không phải trích dẫn từ ba công cụ.

1. Nút bung được phải có mũi tên. Bấm mũi tên mới bung; bấm tên chỉ chọn; bấm đúp mở dữ liệu.
2. Metadata bên phải phải đúng với tên của nó và giúp chọn bảng. Không có dữ liệu thì để trống.
3. Kiểu cột đọc được ngay; ký hiệu phụ không được gây hiểu sai.
4. Mỗi lệnh điều hướng chỉ cần một chỗ.
5. Trạng thái lọc rỗng phải có cách thoát ngay tại chỗ.

## 3. db-pro so với quy chuẩn

**Đang tốt:** lọc tìm cả tên cột và chỉ hiện cột khớp; tô sáng phần khớp; danh sách ảo hoá; chọn
nhiều bằng Shift và phím nền; menu chuột phải đầy đủ (View Data, New Query, DDL, Generate SQL,
Export, Drop); điều khiển bằng mũi tên và Enter; icon PK và FK; ghim và nhóm ảo.

| # | Hạng mục | Kết quả | Bằng chứng |
|---|---|---|---|
| 1 | Bung và chọn | **Chưa đạt** | Dòng bảng không có mũi tên; một lần bấm vào tên bung cả 14 cột và đẩy các bảng khác xuống (`sidebar_view.rs`, `click_sidebar_table`) |
| 2 | Metadata bảng | **Chưa đạt** | Chế độ mặc định là "Row count" nhưng SQLite và MySQL trả `row_count: None`, nên hiện "14 cols" (`sidebar_rows.rs`, `table_count`) |
| 3 | Kiểu cột | **Chưa đạt** | Khoá chính `id` hiện `INTEGER?`, như thể cho phép NULL |
| 4 | Trùng điều hướng | **Một phần** | Chân sidebar có "Schema ER" và "Settings", thanh rail trái đã có hai mục này |
| 5 | Lọc rỗng | **Một phần** | Có "Refresh" nhưng không có "Clear filter" |

## 4. Thứ tự sửa

1. Thêm mũi tên cho dòng bảng; bấm tên chỉ chọn, mũi tên (và phím phải/trái) mới bung; bấm đúp và
   Enter giữ nguyên hành vi mở.
2. Không có số dòng thì không hiện gì ở chế độ Row count; chế độ Column count giữ nguyên.
3. Cột khoá chính không gắn `?`.
4. Bỏ hai liên kết trùng ở chân sidebar.
5. Thêm "Clear filter" vào trạng thái lọc rỗng.

Để sau: kéo bảng vào editor; gõ trên cây để tìm ngay.

## 5. Chưa kiểm

Schema hàng trăm bảng, PostgreSQL (số dòng ước lượng), light mode, menu chuột phải bấm thật.
