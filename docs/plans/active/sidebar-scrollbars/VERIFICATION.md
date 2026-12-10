# Verification

Baseline: `8823bf3172fd4e869342ced7e6db6a7db8773bbd`; chưa commit.

- `cargo +1.100.1 test --locked -p db-pro-ui scroll_area`: 3 passed / 0 failed; light/dark, short/empty/overflow, reserved gutter, pointer drag và wheel.
- Lượt navigator trước bổ sung accessible name: 2 passed / 0 failed, gồm badge clipping và wheel.
- Các gate và runtime capture còn đang thực thi, chưa kết luận.
