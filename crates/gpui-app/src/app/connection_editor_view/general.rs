//! General tab: URL strip, endpoint card and credentials card.

use super::parts::button_label;
use db_pro_protocol::UiDriver;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    input::Input,
    ActiveTheme as _, Icon, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, Div, IntoElement as _, ParentElement as _, Styled as _};

use crate::app::theme::surface_lowest;
use crate::app::{tokens, MigrationShell};
use crate::connection_editor::{format_connection_url_preview, ConnectionEditor, FieldKey, SavePasswordMode};
use db_pro_design_tokens as scale;

use super::parts::{card, field, labeled, select};

const ENVIRONMENTS: [(&str, &str); 4] = [
    ("Development", "Development"),
    ("Staging", "Staging"),
    ("Production", "Production"),
    ("Custom", "Custom"),
];

const AUTH_KINDS: [(&str, &str); 2] = [("password", "Password"), ("ephemeral_token", "Ephemeral token")];

fn url_strip_frame(cx: &Context<MigrationShell>) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .h_9()
        .px_3()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(surface_lowest(cx.theme()))
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(tokens::welcome_caption())
        .child(
            Icon::new(LucideIcon::Link)
                .with_size(px(scale::DIALOG_ICON_FIELD))
                .text_color(cx.theme().info),
        )
}

impl MigrationShell {
    pub(super) fn render_general_tab(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.render_url_strip(editor, cx))
            .child(self.render_endpoint_card(editor, cx));
        if !matches!(editor.template.driver, UiDriver::Sqlite | UiDriver::DuckDb) {
            panel = panel.child(self.render_credentials_card(editor, cx));
        }
        panel.into_any_element()
    }

    fn render_url_strip(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let strip = url_strip_frame(cx);
        let strip = if editor.url_only_mode {
            self.render_url_input(strip, editor, cx)
        } else {
            self.render_url_preview(strip, editor, cx)
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(strip)
            .when_some(editor.uri_error.clone(), |view, error| {
                view.child(
                    div()
                        .text_size(tokens::welcome_caption())
                        .text_color(cx.theme().danger)
                        .child(error),
                )
            })
            .into_any_element()
    }

    /// The strip while the URL is being typed.
    fn render_url_input(&self, strip: Div, editor: &ConnectionEditor, cx: &mut Context<Self>) -> Div {
        let input = Input::new(&editor.uri_input).appearance(false).small();
        strip.child(div().flex_1().min_w_0().child(input)).child(
            Button::new("apply-connection-uri")
                .outline()
                .xsmall()
                .child(button_label("Fill fields"))
                .on_click(cx.listener(|this, _, window, cx| {
                    if let Some(editor) = &mut this.editor {
                        if editor.apply_uri_input(window, cx).is_ok() {
                            editor.set_url_only_mode(false, window, cx);
                        }
                    }
                    cx.notify();
                })),
        )
    }

    /// The strip showing the URL built from the fields.
    fn render_url_preview(&self, strip: Div, editor: &ConnectionEditor, cx: &mut Context<Self>) -> Div {
        let preview = format_connection_url_preview(&editor.draft(cx));
        strip
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(cx.theme().muted_foreground)
                    .child(preview),
            )
            .child(
                Button::new("edit-connection-uri")
                    .ghost()
                    .xsmall()
                    .font_family(cx.theme().font_family.clone())
                    .child(button_label("Edit"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.set_url_only_mode(true, window, cx);
                        }
                        cx.notify();
                    })),
            )
            .child(
                Button::new("paste-connection-uri")
                    .outline()
                    .xsmall()
                    .h_6()
                    .bg(cx.theme().secondary)
                    .font_family(cx.theme().font_family.clone())
                    .child(button_label("Paste URI"))
                    .on_click(cx.listener(|this, _, window, cx| this.paste_connection_uri(window, cx))),
            )
    }

    /// Fills the open form from a connection URL on the clipboard.
    fn paste_connection_uri(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let text = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        editor
            .uri_input
            .update(cx, |state, cx| state.set_value(text.trim().to_owned(), window, cx));
        // A rejected URL is reported in `uri_error`, which the strip shows.
        let _ = editor.apply_uri_input(window, cx);
        editor.test_valid = false;
        cx.notify();
    }

    fn render_endpoint_card(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let environment = ENVIRONMENTS
            .iter()
            .find(|(value, _)| *value == editor.template.environment)
            .map_or("Custom", |(value, _)| value);
        let environment = select(
            "connection-environment",
            environment,
            &ENVIRONMENTS,
            |editor, value| editor.template.environment = value.to_owned(),
            cx,
        );
        let name_row = div()
            .flex()
            .items_end()
            .gap_2()
            .children(field(editor, FieldKey::Name, cx).map(|name| name.flex_1()))
            .child(self.render_color_tag_picker(editor, cx))
            .child(labeled("Environment", environment, cx).w(tokens::dialog_environment_width()));
        let endpoint = match editor.template.driver {
            UiDriver::Sqlite | UiDriver::DuckDb => div()
                .flex()
                .flex_col()
                .gap_2()
                .children(field(editor, FieldKey::Database, cx))
                .child(self.render_sqlite_options(editor, cx)),
            UiDriver::MongoDb => div()
                .flex()
                .flex_col()
                .gap_2()
                .children(field(editor, FieldKey::MongoUri, cx))
                .children(field(editor, FieldKey::Database, cx)),
            _ => div()
                .flex()
                .items_end()
                .gap_2()
                .children(field(editor, FieldKey::Host, cx).map(|host| host.flex_1()))
                .children(field(editor, FieldKey::Port, cx).map(|port| port.w(tokens::dialog_port_width())))
                .children(field(editor, FieldKey::Database, cx).map(|name| name.w(tokens::dialog_database_width()))),
        };
        card(cx)
            .child(name_row)
            .child(endpoint)
            .when(
                matches!(editor.template.driver, UiDriver::Sqlite | UiDriver::DuckDb),
                |view| view.child(self.render_read_only(editor, cx)),
            )
            .into_any_element()
    }

    fn render_credentials_card(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let auth = AUTH_KINDS
            .iter()
            .find(|(value, _)| *value == editor.template.auth_kind)
            .map_or("password", |(value, _)| value);
        let auth = select(
            "connection-auth",
            auth,
            &AUTH_KINDS,
            |editor, value| editor.template.auth_kind = value.to_owned(),
            cx,
        );
        let fields = div()
            .flex()
            .items_end()
            .gap_2()
            .child(labeled("Auth method", auth, cx).w(tokens::dialog_auth_width()))
            .children(field(editor, FieldKey::Username, cx).map(|user| user.flex_1()))
            .children(field(editor, FieldKey::Password, cx).map(|password| password.flex_1()));
        let keychain = Checkbox::new("connection-save-password")
            .text_size(tokens::welcome_ui())
            .line_height(tokens::dialog_line_body())
            .label("Save to local keychain")
            .checked(editor.save_password_mode == SavePasswordMode::Forever)
            .on_change(cx.listener(|this, checked, _, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.save_password_mode = if *checked {
                        SavePasswordMode::Forever
                    } else {
                        SavePasswordMode::Session
                    };
                }
                cx.notify();
            }));
        card(cx)
            .child(fields)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt_1()
                    .border_t_1()
                    .text_size(tokens::welcome_ui())
                    .line_height(tokens::dialog_line_body())
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(self.render_read_only(editor, cx))
                            .child(
                                div()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_size(tokens::welcome_caption())
                                    .text_color(cx.theme().warning)
                                    .child("Safe guard"),
                            ),
                    )
                    .child(keychain),
            )
            .into_any_element()
    }
}
