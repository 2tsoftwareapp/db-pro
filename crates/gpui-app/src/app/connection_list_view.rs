use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Theme, ThemeMode,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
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
            .p_4()
            .rounded(px(8.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().colors.list)
            .child(self.render_connection_details(connection, cx))
            .child(self.render_connection_actions(connection, cx))
            .into_any_element()
    }

    fn render_connection_details(&self, connection: &UiConnectionSummary, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_size(px(16.)).child(Label::new(connection.name.clone())))
            .child(
                div().text_size(px(13.)).text_color(cx.theme().muted_foreground).child(
                    Label::new(format!("{} / {}", connection.driver, connection.database))
                        .text_color(cx.theme().muted_foreground),
                ),
            )
            .when(!connection.driver.eq_ignore_ascii_case("sqlite"), |this| {
                this.child(
                    div().text_size(px(12.)).text_color(cx.theme().muted_foreground).child(
                        Label::new(format!("{}:{}", connection.host, connection.port))
                            .text_color(cx.theme().muted_foreground),
                    ),
                )
            })
            .into_any_element()
    }

    fn render_connection_actions(&self, connection: &UiConnectionSummary, cx: &mut Context<Self>) -> AnyElement {
        let selected_for_open = connection.clone();
        let selected_for_edit = connection.clone();
        div()
            .flex()
            .items_center()
            .gap_3()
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
            .child(self.render_delete_action(&connection.id, cx))
            .into_any_element()
    }

    pub(super) fn render_connections(&self, status: String, cx: &mut Context<Self>) -> AnyElement {
        let mut rows = div().flex().flex_col().w_full();
        if let Some(connections) = &self.connections {
            for connection in connections {
                rows = rows.child(self.render_connection_row(connection, cx));
            }
        }
        let rows = rows.gap_3();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .gap_6()
            .child(self.render_connection_header(cx))
            .when(!self.connections.as_ref().is_some_and(Vec::is_empty), |this| {
                this.child(Label::new(self.displayed_connection_status(status)))
            })
            .when_some(self.error.as_ref(), |this, error| {
                this.child(
                    div()
                        .text_color(cx.theme().danger)
                        .child(Label::new(error.clone()).text_color(cx.theme().danger)),
                )
            })
            .when_some(self.delete.error.as_ref(), |this, error| {
                this.child(
                    div()
                        .text_color(cx.theme().danger)
                        .child(Label::new(error.clone()).text_color(cx.theme().danger)),
                )
            })
            .when(self.connections.as_ref().is_some_and(Vec::is_empty), |this| {
                this.child(self.render_empty_connections(cx))
            })
            .child(rows)
            .into_any_element()
    }

    fn render_empty_connections(&self, cx: &mut Context<Self>) -> AnyElement {
        Empty::new()
            .min_h(px(208.))
            .header(
                EmptyHeader::new()
                    .media(
                        EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                            Icon::new(IconName::HardDrive)
                                .size(px(20.))
                                .text_color(cx.theme().muted_foreground),
                        ),
                    )
                    .title(EmptyTitle::new().child(Label::new("No saved connections yet")))
                    .description(EmptyDescription::new().child(Label::new(
                        "Create a connection to browse tables and run SQL in DB Pro.",
                    ))),
            )
            .child(
                Button::new("empty-new-connection")
                    .primary()
                    .label("New connection")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_new_connection(window, cx);
                    })),
            )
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
                            .child(Label::new("Saved database connections").text_color(cx.theme().muted_foreground)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("toggle-theme")
                            .ghost()
                            .label(if cx.theme().is_dark() {
                                "Light mode"
                            } else {
                                "Dark mode"
                            })
                            .on_click(cx.listener(|_, _, window, cx| {
                                let mode = if cx.theme().is_dark() {
                                    ThemeMode::Light
                                } else {
                                    ThemeMode::Dark
                                };
                                Theme::change(mode, Some(window), cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("reload-connections")
                            .secondary()
                            .label("Reload")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reload_connections();
                                cx.notify();
                            })),
                    )
                    .when(!self.connections.as_ref().is_some_and(Vec::is_empty), |actions| {
                        actions.child(
                            Button::new("new-connection")
                                .primary()
                                .label("New connection")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_new_connection(window, cx);
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn displayed_connection_status(&self, status: String) -> String {
        self.pending_connect
            .as_ref()
            .map_or(status, |(_, connection)| format!("Connecting to {}…", connection.name))
    }
}
