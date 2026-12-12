# Checklist

- [x] Xác nhận contract `DbConnector` / `ProviderFactory` / `SqlDialect` và các caller.
- [x] Tái hiện chênh lệch dialect của composite và provider bằng test đỏ.
- [x] Chuyển dialect về provider sở hữu connection và xóa implementation trùng lặp.
- [x] Cập nhật tài liệu kiến trúc.
- [x] Chạy format, conformance và static check trọng tâm.
- [ ] Thu bằng chứng provider runtime cho SQL sửa JSON trước khi chuyển sang `COMPLETED`.
