use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    label::Label,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, div, px};

use super::MigrationShell;

impl MigrationShell {
    fn render_connection_row(&self, connection: &UiConnectionSummary, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.render_connection_details(connection, cx))
            .child(self.render_connection_actions(connection, cx))
            .into_any_element()
    }

    fn render_connection_details(&self, connection: &UiConnectionSummary, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(Label::new(connection.name.clone()))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new(format!("{} / {}", connection.driver, connection.database))),
            )
            .into_any_element()
    }

    fn render_connection_actions(&self, connection: &UiConnectionSummary, cx: &mut Context<Self>) -> AnyElement {
        let selected_for_open = connection.clone();
        let selected_for_edit = connection.clone();
        div()
            .flex()
            .items_center()
            .gap_3()
            .when(!connection.driver.eq_ignore_ascii_case("sqlite"), |this| {
                this.child(Label::new(format!("{}:{}", connection.host, connection.port)))
            })
            .child(
                Button::new(format!("open-{}", connection.id))
                    .primary()
                    .label(if self.pending_connect.is_some() {
                        "Connecting…"
                    } else {
                        "Open"
                    })
                    .disabled(self.pending_connect.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_connection(selected_for_open.clone(), cx);
                    })),
            )
            .child(
                Button::new(format!("edit-{}", connection.id))
                    .secondary()
                    .label("Edit")
                    .disabled(self.pending_editor_load_request.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_edit_connection(selected_for_edit.id.clone(), cx);
                    })),
            )
            .into_any_element()
    }

    pub(super) fn render_connections(&self, status: String, cx: &mut Context<Self>) -> AnyElement {
        let mut rows = div().flex().flex_col().w_full();
        if let Some(connections) = &self.connections {
            for connection in connections {
                rows = rows.child(self.render_connection_row(connection, cx));
            }
        }

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap_6()
            .child(self.render_connection_header(cx))
            .child(Label::new(self.displayed_connection_status(status)))
            .when_some(self.error.as_ref(), |this, error| {
                this.child(div().text_color(cx.theme().danger).child(Label::new(error.clone())))
            })
            .child(rows)
            .into_any_element()
    }

    fn render_connection_header(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_size(px(24.)).child(Label::new("Connections")))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(cx.theme().muted_foreground)
                            .child(Label::new("Saved database connections")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("reload-connections")
                            .secondary()
                            .label("Reload")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reload_connections();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("new-connection")
                            .primary()
                            .label("New connection")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_new_connection(window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    fn displayed_connection_status(&self, status: String) -> String {
        self.pending_connect
            .as_ref()
            .map_or(status, |(_, connection)| format!("Connecting to {}…", connection.name))
    }
}
