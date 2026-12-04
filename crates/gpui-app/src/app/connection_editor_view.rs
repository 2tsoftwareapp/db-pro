use db_pro_protocol::{UiCommand, UiDriver, UiSslMode};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::connection_fields::{field_visible, render_field};
use super::{ConnectionOperation, MigrationShell};
use crate::connection_editor::{ConnectionEditor, FieldKey};
#[path = "connection_editor_view/path_picker.rs"]
mod path_picker;

impl MigrationShell {
    pub(super) fn render_connection_editor(&self, editor: ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let body = self.render_editor_body(&editor, cx);
        let footer = self.render_editor_footer(&editor, cx);
        let title = if editor.editing_id.is_some() {
            "Edit connection"
        } else {
            "New connection"
        };
        div()
            .flex()
            .flex_col()
            .w_full()
            .flex_1()
            .min_h(px(0.))
            .gap_4()
            .child(self.render_editor_header(title, cx))
            .child(body)
            .child(self.render_feedback(&editor, cx))
            .child(footer)
            .into_any_element()
    }

    fn render_editor_header(&self, title: &str, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_size(px(24.)).child(Label::new(title.to_owned())))
                    .child(
                        div().text_size(px(13.)).text_color(cx.theme().muted_foreground).child(
                            Label::new("Connection settings are stored by the existing DB Pro runtime.")
                                .text_color(cx.theme().muted_foreground),
                        ),
                    ),
            )
            .into_any_element()
    }

    fn render_editor_body(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div()
            .flex()
            .flex_col()
            .gap_5()
            .w_full()
            .flex_1()
            .min_h(px(0.))
            .child(Label::new("Database engine"))
            .child(self.render_driver_picker(editor, cx))
            .child(self.render_fields(editor, cx));
        if editor.template.driver == UiDriver::Sqlite {
            body = body.child(self.render_sqlite_options(editor, cx));
        } else {
            body = body.child(self.render_remote_options(editor, cx));
        }
        if matches!(editor.template.driver, UiDriver::Postgres | UiDriver::Mysql) {
            body = body.child(self.render_auth_options(editor, cx));
        }
        body = body.child(self.render_metadata_options(editor, cx));
        body.pb_4().overflow_y_scrollbar().into_any_element()
    }

    fn render_fields(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut fields = div().flex().flex_wrap().gap_4().w_full();
        for field in &editor.fields {
            if field_visible(field.key, &editor.template) {
                let browsable = match field.key {
                    FieldKey::Database => editor.template.driver == UiDriver::Sqlite,
                    key => key == FieldKey::SshPrivateKey,
                };
                let element = if browsable {
                    path_picker::render_path_field(field, cx)
                } else {
                    render_field(field)
                };
                fields = fields.child(element);
            }
        }
        fields.into_any_element()
    }

    fn render_driver_picker(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut drivers = div().flex().flex_wrap().gap_2();
        for (id, label, driver) in [
            ("postgres", "PostgreSQL", UiDriver::Postgres),
            ("sqlite", "SQLite", UiDriver::Sqlite),
            ("mysql", "MySQL", UiDriver::Mysql),
            ("sqlserver", "SQL Server", UiDriver::SqlServer),
            ("oracle", "Oracle", UiDriver::Oracle),
        ] {
            let selected = editor.template.driver == driver;
            drivers = drivers.child(
                Button::new(format!("driver-{id}"))
                    .label(label)
                    .when(selected, |button| button.primary())
                    .when(!selected, |button| button.secondary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.template.driver = driver;
                            editor.test_valid = false;
                            editor.error = None;
                        }
                        cx.notify();
                    })),
            );
        }
        drivers.into_any_element()
    }

    fn render_remote_options(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(Label::new("TLS mode"))
            .child(self.render_ssl_picker(editor, cx))
            .child(Label::new("Environment"))
            .child(self.render_environment_picker(editor, cx))
            .child(self.render_ssh_toggle(editor, cx))
            .into_any_element()
    }

    fn render_ssl_picker(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut modes = div().flex().flex_wrap().gap_2();
        for (id, label, mode) in [
            ("disable", "Disable", UiSslMode::Disable),
            ("require", "Require", UiSslMode::Require),
            ("verify-ca", "Verify CA", UiSslMode::VerifyCa),
            ("verify-full", "Verify Full", UiSslMode::VerifyFull),
        ] {
            let selected = editor.template.ssl_mode == mode;
            modes = modes.child(
                Button::new(format!("ssl-{id}"))
                    .label(label)
                    .when(selected, |button| button.primary())
                    .when(!selected, |button| button.secondary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.template.ssl_mode = mode;
                            editor.test_valid = false;
                        }
                        cx.notify();
                    })),
            );
        }
        modes.into_any_element()
    }

    fn render_environment_picker(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut environments = div().flex().flex_wrap().gap_2();
        for environment in ["Development", "Staging", "Production", "Custom"] {
            let selected = editor.template.environment == environment;
            environments = environments.child(
                Button::new(format!("environment-{}", environment.to_ascii_lowercase()))
                    .label(environment)
                    .when(selected, |button| button.primary())
                    .when(!selected, |button| button.secondary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.template.environment = environment.to_owned();
                            editor.test_valid = false;
                        }
                        cx.notify();
                    })),
            );
        }
        environments.into_any_element()
    }

    fn render_ssh_toggle(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        Checkbox::new("connection-ssh-enabled")
            .label("Use SSH tunnel")
            .checked(editor.template.ssh_tunnel_enabled)
            .on_change(cx.listener(|this, value, _, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.template.ssh_tunnel_enabled = *value;
                    editor.test_valid = false;
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_sqlite_options(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        Checkbox::new("connection-create-if-missing")
            .label("Create the SQLite database file if it does not exist")
            .checked(editor.template.create_if_missing)
            .on_change(cx.listener(|this, value, _, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.template.create_if_missing = *value;
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_auth_options(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut options = div().flex().flex_wrap().gap_2();
        for auth in [("password", "Password"), ("ephemeral_token", "Ephemeral token")] {
            let selected = editor.template.auth_kind == auth.0;
            options = options.child(
                Button::new(format!("auth-{}", auth.0))
                    .label(auth.1)
                    .when(selected, |button| button.primary())
                    .when(!selected, |button| button.secondary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.template.auth_kind = auth.0.to_owned();
                            editor.test_valid = false;
                        }
                        cx.notify();
                    })),
            );
        }
        options.into_any_element()
    }

    fn render_feedback(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_2();
        if let Some(error) = editor.error.clone() {
            feedback = feedback.child(
                div()
                    .text_color(cx.theme().danger)
                    .child(Label::new(error).text_color(cx.theme().danger)),
            );
        }
        if editor.error.is_some() && editor.editing_id.is_some() && editor.template.driver != UiDriver::Sqlite {
            let hint = "Test connection uses only the password typed here, not the saved one.";
            feedback = feedback.child(Label::new(hint).text_color(cx.theme().muted_foreground));
        }
        if editor.test_valid && editor.test_matches_current(cx) {
            feedback = feedback.child(div().text_color(cx.theme().success).child(
                Label::new("Connection test succeeded for the current form values.").text_color(cx.theme().success),
            ));
        }
        if self.confirm_discard {
            feedback = feedback.child(self.render_discard_confirmation(cx));
        }
        feedback.into_any_element()
    }

    fn render_discard_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(Label::new("Discard unsaved connection changes?"))
            .child(
                Button::new("discard-connection-changes")
                    .danger()
                    .label("Discard")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editor = None;
                        this.confirm_discard = false;
                        this.pending_connection = None;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("keep-connection-editing")
                    .secondary()
                    .label("Keep editing")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_discard = false;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_metadata_options(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_4()
            .child(
                Checkbox::new("connection-readonly")
                    .label("Read only")
                    .checked(editor.template.readonly)
                    .on_change(cx.listener(|this, value, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.template.readonly = *value;
                            editor.test_valid = false;
                        }
                        cx.notify();
                    })),
            )
            .child(
                Checkbox::new("connection-favorite")
                    .label("Favorite")
                    .checked(editor.template.favorite)
                    .on_change(cx.listener(|this, value, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.template.favorite = *value;
                            editor.test_valid = false;
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_editor_footer(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let pending = self.pending_connection.is_some();
        let is_testing = self
            .pending_connection
            .as_ref()
            .is_some_and(|pending| pending.operation == ConnectionOperation::Test);
        div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .child(
                Button::new("cancel-connection-edit")
                    .secondary()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| this.request_close_editor(cx))),
            )
            .child(self.render_submit_actions(editor, pending, is_testing, cx))
            .into_any_element()
    }

    fn render_submit_actions(
        &self,
        editor: &ConnectionEditor,
        pending: bool,
        is_testing: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("test-connection")
                    .secondary()
                    .label(if is_testing { "Cancel test" } else { "Test connection" })
                    .disabled(pending && !is_testing)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this
                            .pending_connection
                            .as_ref()
                            .is_some_and(|pending| pending.operation == ConnectionOperation::Test)
                        {
                            if let Some(pending) = this.pending_connection.take() {
                                let _ = this.bridge.send(UiCommand::CancelTestConnection {
                                    request_id: pending.request_id,
                                });
                                if let Some(editor) = &mut this.editor {
                                    editor.test_valid = false;
                                }
                            }
                            cx.notify();
                        } else {
                            this.submit_connection(ConnectionOperation::Test, cx);
                        }
                    })),
            )
            .child(
                Button::new("save-connection")
                    .primary()
                    .label(if editor.editing_id.is_some() {
                        "Update connection"
                    } else {
                        "Save connection"
                    })
                    .disabled(pending)
                    .on_click(cx.listener(|this, _, _, cx| this.submit_connection(ConnectionOperation::Save, cx))),
            )
            .into_any_element()
    }
}
