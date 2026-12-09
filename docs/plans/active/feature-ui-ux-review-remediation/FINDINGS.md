# Findings

Baseline `8823bf3172fd4e869342ced7e6db6a7db8773bbd`.

P1 table copy được xác nhận tại baseline trong `crates/core/src/application/table_copy.rs`, hàm `write_statements`: DELETE trước INSERT. Đã sửa trong working tree: UPDATE các cột được copy ngoài conflict key, giữ khóa hiện hữu và cột riêng ở đích; guard yêu cầu đúng một hàng. Core 609/609, SQLite 4/4 và PostgreSQL 2/2 pass; xem `IMPLEMENTATION_EVIDENCE.md`. Giữ gate review/UI runtime mở, chưa đánh dấu hoàn tất toàn bộ remediation.

CI dispatch-only được xác nhận trong `.github/workflows/ci.yml`; đã bổ sung pull_request cho main. Chưa có GitHub run để xác nhận thực thi.

Năm finding P2 cùng các gate release/runtime trong review vẫn mở; chưa có bằng chứng đóng.
