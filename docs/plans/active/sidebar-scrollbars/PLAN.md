# Scrollbar sidebar

Trạng thái: IMPLEMENTING. Baseline: `8823bf3172fd4e869342ced7e6db6a7db8773bbd` (workspace có thay đổi trước task).

Hiện scrollbar khi Explorer/sidebar tràn nội dung; thumb bo tròn 4 px, hover 8 px, rãnh 12 px; dùng màu theme. Thêm opt-in vào core ScrollArea, giữ policy mặc định của các vùng khác. Tính độ rộng nội dung sau khi trừ gutter để không che tên/badge. Kiểm chứng kéo thumb, wheel, nội dung ngắn/dài và light/dark ở ba kích thước. Không đổi kết nối hoặc dữ liệu DB.
