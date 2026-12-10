# Findings

Baseline SHA: `8823bf3172fd4e869342ced7e6db6a7db8773bbd`.

- P2: `egui 0.38.0` default TextEdit style đặt `align2=LEFT_TOP`; component
  singleline kế thừa style nên text lệch lên trên. Dùng explicit `LEFT_CENTER`.
- P2: search thêm nút clear khi có text, nút cao hơn hàng ban đầu có thể làm
  hàng lớn lên sau khi text đã layout. Dự trù chiều cao nút từ token.
- P2: native host tắt eframe default features nhưng không bật `clipboard`.
  `egui-winit` chỉ dùng clipboard fallback nội bộ khi feature tắt. Bật feature
  để nối clipboard hệ thống, không tự viết clipboard adapter.
- Kế thừa/ngoài scope: capture new-connection có phần engine selector bị cắt
  ở mép scroll; không coi toàn form đã đạt visual acceptance.

Không có thay đổi database; không suy ra clipboard Wayland từ bằng chứng X11.
