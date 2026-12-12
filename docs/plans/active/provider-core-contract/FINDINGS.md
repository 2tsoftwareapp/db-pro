# Phát hiện

## F-01 — Dialect của composite lệch khỏi provider (P1)

Tại baseline SHA `93a6905371ea24d03b2441cb7faa774938f42f9b`, `crates/infrastructure/src/connector.rs:123-158,552-574` tự định nghĩa dialect và chọn theo driver. Các provider connector đã triển khai `SqlDialect` qua `DbConnector::dialect`. Bản sao trong composite thiếu quy tắc so sánh JSON khi sửa dữ liệu của PostgreSQL và SQLite. Regression test ban đầu nhận `"payload" = ?` thay vì `json("payload") = json(?)` của SQLite provider.

Bản sửa chuyển lời gọi về provider đang kết nối và xóa dialect trùng lặp. SQL so sánh JSON sinh qua composite sẽ đổi theo provider; kiểm chứng database runtime vẫn còn thiếu.

## Ranh giới cho provider tiếp theo

Interface hiện tại dành cho SQL. Oracle, PostgreSQL, SQLite, MySQL và SQL Server đã triển khai. `DriverType` chưa có MongoDB; truy vấn document cần một contract thao tác riêng, tránh tạo implementation SQL giả.
