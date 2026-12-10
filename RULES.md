# UI Rules — DB Pro

Bắt buộc cho toàn bộ `crates/ui`. Mọi widget mà người dùng thấy/phải tương tác
**MUST** đi qua core components trong `crates/ui/src/components`. Không gọi trực
tiếp widget nguyên bản của egui trong view code.

## 1. Component-first

| Cần | Dùng | KHÔNG dùng |
|---|---|---|
| Button / icon button | `components::button::Button` | `ui.button`, `egui::Button` |
| Checkbox | `components::selection::Checkbox` | `ui.checkbox`, `egui::Checkbox` |
| Switch / toggle | `components::selection::Switch` | `ui.toggle_value`, `egui::widgets::...` |
| Radio | `components::selection::Radio` | `ui.radio`, `egui::RadioButton` |
| Slider | `components::selection::Slider` | `ui.add(egui::Slider)` |
| Single-line input | `components::input::Input` | `ui.text_edit_singleline`, `egui::TextEdit` |
| Password | `components::input::PasswordInput` | `TextEdit::password` |
| Multi-line text | `components::input::Textarea` | `TextEdit::multiline` |
| Select / dropdown | `components::select::Select` | `egui::ComboBox`, `selectable_value` list |
| Tabs / segmented | `components::tabs::*` (`SegmentedTabs`) | `selectable_label` rows tự chế |
| Scroll container | `components::scroll_area::ScrollArea` | `egui::ScrollArea` trong view mới |
| Dialog / modal / sheet | `components::dialog::*` | `egui::Window`, `egui::Area` |
| Card / panel | `components::card::*` | `egui::Frame` với fill/stroke tự chế |
| Badge / status pill | `components::badge::*` | `ui.label` + `Frame` tự chế |
| Alert / notice | `components::alert::*` | label màu + separator tự chế |
| Tooltip / hover card | `components::hover_card::*` | `response.on_hover_text` khi cần card |
| Separator | `components::separator::Separator` | `ui.separator` (chỉ khi separator mặc định đủ) |
| Tree / nav tree | `components::tree::*` | `CollapsingHeader` tự style |
| Form field + label | `components::form::*` | label + widget ghép tay lặp lại |

Quy tắc bao trùm: nếu core component tồn tại cho pattern đó thì MUST dùng nó.
Nếu chưa tồn tại, MUST thêm vào `crates/ui/src/components` rồi dùng — không được
inline một widget tự chế ở view.

## 2. Layout primitives cho phép

Được phép dùng trực tiếp ở mọi nơi (đây là layout, không phải widget):

- `ui.horizontal`, `ui.vertical`, `ui.columns`, `ui.group` (không border tự chế)
- `ui.label` / `RichText` cho text thuần — **text color MUST đi qua token theme**
- `ui.add_space`, `ui.allocate_*` cho spacing/layout
- `ui.painter()` cho canvas custom (ER diagram, charts, editor)

## 3. Theme tokens

- Mọi màu MUST lấy từ `DbProTheme` / `crate::tokens::*`. Cấm literal `Color32::...`
  trong view (trừ `Color32::TRANSPARENT`, `PLACEHOLDER`).
- Không hard-code font size/spacing; dùng `SPACE_*`, `RADIUS_*`, `font_*()`,
  `DbProTheme::ui_*_font`.
- Widget mới trong `components/` MUST nhận `DbProTheme` và render được cả light
  lẫn dark mà không if-else theo theme ở caller.

## 4. Trạng thái

Mọi interactive component MUST render đủ: default / hover / active / focus /
disabled. Disabled dùng `text_disabled`/`surface_*` tương ứng — không để egui
fallback quyết định.

## 5. Ngoại lệ

Chỉ cho phép egui nguyên bản khi:

- Code bên trong chính `components/` (components bọc egui là nhiệm vụ của nó).
- Dev-tools/debug surface trong `dev_tools/` (đánh dấu comment `// dev-only`).
- `egui::ScrollArea` bọc bởi `components::scroll_area` — view không gọi trực tiếp.
- Text inside editor/renderer (custom canvas paint — ngoài scope widget).

Mỗi ngoại lệ khác MUST có comment `// ui-rules: <lý do>` ngay tại dòng đó.

## 6. Kiểm tra

Trước khi merge UI diff:

```bash
grep -rn 'ui\.checkbox\|ui\.button(\|ui\.radio\|ui\.toggle_value\|egui::ComboBox\|egui::Slider\|ui\.text_edit_' crates/ui/src --include='*.rs' | grep -v 'components/\|dev_tools/\|ui-rules:'
```

Output phải rỗng. Thêm pattern mới vào lệnh này khi rule phình ra.

## 7. Context menu (GPUI)

- Dùng GPUI Kit `ContextMenuExt` và `PopupMenu` để dựng menu.
- Lấy mục menu từ hàm thuần `*_menu_entries`, có unit test cho thứ tự và trạng thái.
- Nhãn dài tối đa 14 ký tự, gồm 1–2 từ; thứ tự: làm việc → phiên → quản lý.
- Mục xóa nằm cuối, dùng danger style và gọi luồng xác nhận hiện có.
- Nội dung sao chép không chứa mật khẩu hoặc secret.
- Không hiển thị mục khi chưa có handler thực sự.
- Trạng thái pending của một hàng (`Connecting…`, `Deleting…`) phải so theo id của hàng đó. Trạng thái bận chung của màn hình chỉ được disable, không được đổi nhãn hay ẩn mục của hàng khác.

## 8. Sidebar (GPUI)

- Thanh icon và schema explorer chỉ dùng component GPUI Kit (`Button`, `Tooltip`, `Kbd`, `TabBar`, `Tag`, `Skeleton`, `Empty`); `div` chỉ để dàn layout.
- Màu theo loại object lấy từ một hàm duy nhất `object_kind_color` trong `app/theme.rs`; icon theo loại lấy từ `sidebar_model::object_icon`. View không tự chọn màu hay icon.
- Danh sách mục (`rail_items`, `build_rows`) sinh từ hàm thuần có unit test; trạng thái chọn và mở rộng so theo id.
- Tooltip chỉ hiện phím tắt có thật trong bảng keybinding, không đặt phím tắt mới trong view.
- Loading dùng `Skeleton`, rỗng hoặc không khớp bộ lọc dùng `Empty`, lỗi có nút thử lại.
