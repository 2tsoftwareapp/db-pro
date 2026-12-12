# Contract lõi cho provider

**State:** RUNTIME_VERIFY

## Mục tiêu

Dùng một interface DB Pro cho các SQL provider hiện có và để implementation của từng provider là nguồn quy tắc duy nhất. SQL provider mới triển khai `ProviderFactory`, `DbConnector`, `SqlDialect`, công bố capability và giải mã giá trị, rồi đăng ký với `CompositeConnector`.

## Phạm vi

- Giữ nguyên các provider port public trong `db-pro-core`.
- Cho `CompositeConnector::dialect` gọi connector đang sở hữu handle.
- Kiểm tra đường composite với một quy tắc SQL riêng của provider.
- Ghi rõ seam mở rộng và các provider đang được hỗ trợ.

## Ngoài phạm vi

- Copy toàn bộ driver upstream vào `vendor/` hoặc chuyển các provider module sang crate mới.
- Triển khai MongoDB hoặc mô hình document trong lát này. MongoDB cần contract thao tác document và capability tương ứng trước khi đăng ký.
- Đổi ngữ nghĩa connection, transaction hoặc query ngoài phần dispatch dialect.

## Tiêu chí chấp nhận

1. Composite trả cùng hành vi dialect với provider đang kết nối, gồm so sánh JSON của SQLite.
2. `CompositeConnector` không còn implementation dialect trùng lặp.
3. Test dialect của SQL provider và conformance trọng tâm pass.
4. Bằng chứng runtime provider được tách khỏi bằng chứng source/unit.
