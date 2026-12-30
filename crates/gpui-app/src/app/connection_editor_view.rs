//! "Data Sources" modal dialog: header, driver catalog on the left, tabbed form on the right,
//! and a fixed footer, so switching tabs never changes the dialog's height.

use crate::app::theme::surface_card;
use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{button::Button, ActiveTheme as _, StyledExt as _};
use gpui_kit::{
    div, relative, AnyElement, Context, InteractiveElement as _, IntoElement as _, KeyDownEvent, MouseButton,
    ParentElement as _, Styled as _,
};

use super::{ConnectionOperation, MigrationShell};
use crate::connection_editor::ConnectionEditor;

#[path = "connection_editor_view/catalog.rs"]
mod catalog;
#[path = "connection_editor_view/detail.rs"]
mod detail;
#[path = "connection_editor_view/feedback.rs"]
mod feedback;
#[path = "connection_editor_view/general.rs"]
mod general;
#[path = "connection_editor_view/options.rs"]
mod options;
#[path = "connection_editor_view/parts.rs"]
mod parts;
#[path = "connection_editor_view/path_picker.rs"]
mod path_picker;
#[path = "connection_editor_view/pickers.rs"]
mod pickers;
#[path = "connection_editor_view/ssh_tls.rs"]
mod ssh_tls;

pub(super) use catalog::DIALOG_DRIVERS;
use parts::{badge, tile, TileKind};

impl MigrationShell {
    pub(super) fn render_connection_editor_modal(
        &self,
        editor: ConnectionEditor,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let card = div()
            .id("connection-editor-modal-card")
            .flex()
            .flex_col()
            .w(tokens::dialog_width())
            .max_w_full()
            .h(relative(0.9))
            .rounded(tokens::radius_lg())
            .border_1()
            .border_color(cx.theme().border)
            .bg(surface_card(cx.theme()))
            .text_color(cx.theme().foreground)
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.render_editor_header(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(self.render_driver_catalog(&editor, cx))
                    .child(self.render_editor_detail(&editor, cx)),
            )
            .children(self.confirm_discard.then(|| self.render_discard_confirmation(cx)))
            .child(self.render_editor_footer(&editor, cx));

        div()
            .id("connection-editor-modal-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .px_6()
            .bg(cx.theme().overlay)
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

    fn render_editor_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let info = cx.theme().info;
        div()
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .px_6()
            .py_4()
            .bg(cx.theme().secondary)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(tile(LucideIcon::Cable, info, TileKind::Header, cx))
                    .child(
                        div()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_size(tokens::text_title())
                                            .line_height(tokens::dialog_line_title())
                                            .font_semibold()
                                            .child("Data Sources"),
                                    )
                                    .child(badge(format!("{} drivers", DIALOG_DRIVERS.len()), info, cx)),
                            )
                            .child(
                                div()
                                    .text_size(tokens::welcome_ui())
                                    .line_height(tokens::dialog_line_body())
                                    .text_color(cx.theme().muted_foreground)
                                    .child("SQL and document databases, local or over TLS and SSH"),
                            ),
                    ),
            )
            .child(
                Button::new("close-connection-modal")
                    .outline()
                    .size_8()
                    .rounded(cx.theme().radius_lg)
                    .bg(cx.theme().secondary)
                    .icon(LucideIcon::X)
                    .tooltip("Close")
                    .on_click(cx.listener(|this, _, _, cx| this.request_close_editor(cx))),
            )
            .into_any_element()
    }
}
