use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::workspace_section::render_section_body;
use super::MigrationShell;

impl MigrationShell {
    pub(super) fn render_query(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(workspace) = self.active_workspace() else {
            return div().into_any_element();
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w(px(0.)).child(self.render_workspace_tabs(cx)))
                    .child(
                        Button::new("back-to-connections")
                            .secondary()
                            .label("Connections")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_connections();
                                cx.notify();
                            })),
                    ),
            )
            // Its own row: beside the connection tabs, a second connection pushed buttons off screen.
            .child(div().flex().child(self.render_section_switcher(workspace.section, cx)))
            .child(self.render_workspace_feedback(cx))
            .child(
                if self.pending_disconnect.as_ref().is_some_and(|(_, connection_id)| {
                    Some(connection_id.as_str()) == self.active_workspace_id.as_deref()
                }) {
                    div().flex_1().child("Disconnecting…").into_any_element()
                } else {
                    render_section_body(workspace)
                },
            )
            .into_any_element()
    }
}
