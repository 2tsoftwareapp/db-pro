# Khắc phục review feature/UI/UX ngày 2026-12-09

Trạng thái: IMPLEMENTING. Baseline: `8823bf3172fd4e869342ced7e6db6a7db8773bbd`.

Phạm vi: toàn bộ finding trong `docs/release/2026-12-09-feature-ui-ux-review.md`.
Làm trực tiếp trên main theo yêu cầu workspace. Giữ binary native cho tới khi đủ gate cutover.

1. Đổi table-copy Replace sang UPDATE theo conflict key, giữ cột riêng của đích; kiểm chứng composite key, collation, rollback và affected-row guards; PostgreSQL và SQLite riêng.
2. Export snapshot theo sort/filter đang hiển thị; kiểm thử serialization và lựa chọn result set.
3. Bổ sung nhãn điều hướng, locale catalog cho mọi panel và context Agent có thể kiểm soát; kiểm chứng runtime Light/Dark, keyboard, accessibility và ba viewport.
4. Đồng bộ migration/provider matrix và release qualification; giữ evidence cũ gắn SHA cũ.
5. Bật CI trên pull request; chạy các quality gate và ghi evidence thực tế.

Không đóng finding bằng source inspection nếu còn thiếu runtime evidence.

## Mục tiêu và ngoài phạm vi

Mục tiêu: khắc phục từng finding của review, với bằng chứng có thể tái kiểm tra và không làm mất dữ liệu đích.
Ngoài phạm vi: GPUI cutover, mở rộng provider, thay binary phát hành, thay đổi frontend archive, hoặc coi evidence lịch sử là qualification của HEAD.

## Kiến trúc và ranh giới

- Core sở hữu SQL parameterized và semantics table copy; connector giữ transaction và kiểm tra affected rows. Không ghép literal/identifier chưa quote vào SQL.
- GPUI workbench tạo snapshot export từ cùng thứ tự/filter của grid; exporter chỉ serialize snapshot. Không đổi dữ liệu query gốc.
- Điều hướng dùng GPUI Kit; màu trong theme layer. Chuỗi UI thuộc locale catalog. Context Agent đi qua request hiện có, chỉ chứa dữ liệu người dùng có thể kiểm soát.
- Hồ sơ migration/release phân biệt source, automated, provider runtime và UI runtime. CI giữ nguyên job/gate, chỉ bổ sung trigger PR.

## Tiêu chí nghiệm thu

| Hạng mục | Điều kiện đóng |
|---|---|
| Table copy P1 | Regression tests cho composite/non-leading key, collation, rollback, zero/multi-row guard; runtime PostgreSQL và SQLite riêng chứng minh target-only columns và cascade children được giữ; không DELETE/reinsert hàng khớp. |
| Export | Tests sort tăng/giảm, filter, chọn result set và các format; runtime file có cùng hàng/thứ tự với grid. |
| Navigation | Nhãn khu vực có thể tìm thấy; keyboard/focus kiểm chứng trên app chạy. |
| Localization | Năm locale đủ key; validation/confirmation/loading/error/empty/unsupported dùng catalog; kiểm tra runtime các luồng đã sửa. |
| Agent | Context phản ánh SQL/schema/selection hiện hành và có kiểm soát gửi; fixture kiểm chứng ask/tool/patch stale/approve/revert/cancel/provider error; thiếu credentials được ghi pending. |
| Evidence | Matrix provider × workflow × state ghi SHA, automated result, runtime artifact và disposition; supersede mâu thuẫn lịch sử bằng evidence cụ thể. |
| CI/release | actionlint pass và GitHub run thật; candidate SHA nhất quán; R-01 chỉ đóng khi Mac quit exit 0 và state được lưu. |

Mọi UI sửa phải có ảnh đã tự xem ở Light/Dark, 1280×800, 1440×900, 1920×1080 và các state áp dụng; keyboard/focus/screen-reader ghi kết quả riêng. Chạy fmt/check/clippy/test workspace và locked native release build theo AGENTS.md. Gate chưa chạy/không đủ môi trường giữ pending; không đánh dấu COMPLETED.
