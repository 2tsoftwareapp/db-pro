//! DataGrip-style "Data Sources and Drivers" modal dialog: fixed-height 3-column
//! master-detail layout (category rail, Data Sources / Drivers list, tabbed detail form)
//! so switching tabs or categories never changes the modal height.

use crate::app::theme::islands_palette;
use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    ActiveTheme as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, hsla, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, KeyDownEvent, MouseButton,
    ParentElement as _, Styled as _,
};

use super::{ConnectionOperation, MigrationShell};
use crate::connection_editor::ConnectionEditor;

#[path = "connection_editor_view/feedback.rs"]
mod feedback;
#[path = "connection_editor_view/master_list.rs"]
mod master_list;
#[path = "connection_editor_view/path_picker.rs"]
mod path_picker;
#[path = "connection_editor_view/pickers.rs"]
mod pickers;
#[path = "connection_editor_view/tabs.rs"]
mod tabs;

const MODAL_WIDTH: f32 = 940.0;
const MODAL_HEIGHT: f32 = 640.0;

impl MigrationShell {
    pub(super) fn render_connection_editor_modal(
        &self,
        editor: ConnectionEditor,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let card = div()
            .id("connection-editor-modal-card")
            .flex()
            .flex_col()
            .w(px(MODAL_WIDTH))
            .max_w_full()
            .h(px(MODAL_HEIGHT))
            .max_h_full()
            .rounded(px(12.))
            .border_1()
            .border_color(palette.island_border)
            .bg(palette.island_bg)
            .text_color(cx.theme().foreground)
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.render_editor_header(&editor, cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .overflow_hidden()
                    .child(self.render_dialog_category_rail(&editor, cx))
                    .child(self.render_dialog_master_list(&editor, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .h_full()
                            .min_h(px(0.))
                            .overflow_hidden()
                            .child(self.render_editor_body(&editor, cx))
                            .children(self.render_editor_feedback(&editor, cx)),
                    ),
            )
            .child(self.render_editor_footer(&editor, cx));

        div()
            .id("connection-editor-modal-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .bg(hsla(0., 0., 0., 0.55))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.request_close_editor(cx)),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let key = event.keystroke.key.as_str();
                if key.eq_ignore_ascii_case("escape") {
                    this.request_close_editor(cx);
                    cx.stop_propagation();
                    return;
                }
                let primary_mod = if cfg!(target_os = "macos") {
                    event.keystroke.modifiers.platform
                } else {
                    event.keystroke.modifiers.control
                };
                if primary_mod && key.eq_ignore_ascii_case("s") && this.pending_connection.is_none() {
                    this.submit_connection(ConnectionOperation::SaveAndClose, cx);
                    cx.stop_propagation();
                }
            }))
            .child(card)
            .into_any_element()
    }

    fn render_editor_header(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(38.))
            .flex_shrink_0()
            .px_4()
            .bg(palette.shell_bg)
            .border_b_1()
            .border_color(palette.island_border)
            .child(div().w(px(140.)))
            .child(
                div()
                    .text_size(tokens::text_ui())
                    .font_semibold()
                    .text_color(cx.theme().foreground)
                    .child(Label::new("Data Sources and Drivers")),
            )
            .child(
                div()
                    .w(px(140.))
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(self.render_inline_test_chip(editor, cx))
                    .child(
                        Button::new("close-connection-modal")
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::X)
                            .tooltip("Close (Esc)")
                            .on_click(cx.listener(|this, _, _, cx| this.request_close_editor(cx))),
                    ),
            )
            .into_any_element()
    }
}
