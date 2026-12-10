# Findings

Baseline: `8823bf3172fd4e869342ced7e6db6a7db8773bbd`.

P2: core ScrollArea ép AlwaysHidden; theme cũng để opacity thumb khi nghỉ bằng 0 và dùng màu background trùng panel. Sidebar cuộn bằng wheel nhưng không có thanh kéo nhìn thấy. Width nội dung tính trước scroll container phải chuyển vào trong để tính đúng phần gutter mới.

Quyết định: opt-in `.scrollbars(true)`, VisibleWhenNeeded và style chung trong DbProTheme; không thêm scroll implementation riêng. Hai sidebar caller đặt tên accessibility cho scrollbar.
