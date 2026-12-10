# Input alignment và clipboard native

Trạng thái: `RUNTIME_VERIFY`.

Mục tiêu: input một dòng giữ vị trí/chiều cao khi bắt đầu nhập, chữ và placeholder
căn giữa; copy/paste nối với clipboard hệ thống.

Baseline: `8823bf3172fd4e869342ced7e6db6a7db8773bbd`; thay đổi chưa commit trên `main`.
Phạm vi: `Input`, `PasswordInput`, `SearchInput`, test hình học và feature clipboard
của native host. Không đổi query/data mutation, provider hoặc Makefile trong lát này.

Tiêu chí: test hồi quy pass; ảnh Light/Dark ở ba viewport; release locked build;
round-trip clipboard hệ thống. X11 đã kiểm chứng; Wayland/macOS/Windows còn pending.
