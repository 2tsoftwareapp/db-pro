//! Connection Editor: centered 720px max-width sections, 2-column grids,
//! inline test status chip, and sticky bottom action bar.

use crate::app::tokens;
use db_pro_protocol::{UiCommand, UiDriver, UiSslMode};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tab::{Tab, TabBar},
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _,
    Styled as _,
};

use super::connection_fields::{field_visible, render_field};
use super::{ConnectionOperation, MigrationShell};
use crate::connection_editor::{ConnectionEditor, ConnectionEditorTab, FieldKey};
#[path = "connection_editor_view/path_picker.rs"]
mod path_picker;

const CORE_KEYS: [FieldKey; 7] = [
    FieldKey::Name,
    FieldKey::MongoUri,
    FieldKey::Database,
    FieldKey::Host,
    FieldKey::Port,
    FieldKey::Username,
    FieldKey::Password,
];

const TLS_KEYS: [FieldKey; 3] = [
    FieldKey::SslRootCertPath,
    FieldKey::SslClientCertPath,
    FieldKey::SslClientKeyPath,
];

const SSH_KEYS: [FieldKey; 5] = [
    FieldKey::SshHost,
    FieldKey::SshPort,
    FieldKey::SshUser,
    FieldKey::SshPrivateKey,
    FieldKey::SshProfileId,
];

const CLOUD_META_KEYS: [FieldKey; 5] = [
    FieldKey::Group,
    FieldKey::Tags,
    FieldKey::CloudPreset,
    FieldKey::CloudSnippet,
    FieldKey::CloudGuidance,
];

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
            .max_w(px(720.))
            .mx_auto()
            .flex_1()
            .min_h(px(0.))
            .gap_4()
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
                    this.submit_connection(ConnectionOperation::Save, cx);
                    cx.stop_propagation();
                }
            }))
            .child(self.render_editor_header(title, &editor, cx))
            .child(body)
            .child(self.render_feedback(&editor, cx))
            .child(footer)
            .into_any_element()
    }

    fn render_editor_header(&self, title: &str, editor: &ConnectionEditor, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(tokens::text_page_title())
                            .child(Label::new(title.to_owned())),
                    )
                    .child(
                        div()
                            .text_size(tokens::text_ui())
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                Label::new("Connection settings are stored securely by the DB Pro runtime.")
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    ),
            )
            .child(self.render_inline_test_chip(editor, cx))
            .into_any_element()
    }

    fn render_inline_test_chip(&self, editor: &ConnectionEditor, cx: &Context<Self>) -> AnyElement {
        let is_testing = self
            .pending_connection
            .as_ref()
            .is_some_and(|pending| pending.operation == ConnectionOperation::Test);
        if is_testing {
            return render_status_chip(
                Spinner::new().xsmall().color(cx.theme().primary).into_any_element(),
                "Testing connection…",
                cx.theme().foreground,
                cx,
            );
        }
        if editor.test_valid && editor.test_matches_current(cx) {
            return render_status_chip(
                Icon::new(LucideIcon::CircleCheck)
                    .size(px(14.))
                    .text_color(cx.theme().success)
                    .into_any_element(),
                "Connection verified",
                cx.theme().success,
                cx,
            );
        }
        if editor.error.is_some() {
            return render_status_chip(
                Icon::new(LucideIcon::CircleX)
                    .size(px(14.))
                    .text_color(cx.theme().danger)
                    .into_any_element(),
                "Check required",
                cx.theme().danger,
                cx,
            );
        }
        div().into_any_element()
    }

    fn render_editor_body(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let is_file_or_document = matches!(editor.template.driver, UiDriver::Sqlite | UiDriver::MongoDb);
        let tabs: Vec<(ConnectionEditorTab, &'static str)> = if is_file_or_document {
            vec![
                (ConnectionEditorTab::General, "General"),
                (ConnectionEditorTab::Security, "Options"),
                (ConnectionEditorTab::Advanced, "Advanced"),
            ]
        } else {
            vec![
                (ConnectionEditorTab::General, "General"),
                (ConnectionEditorTab::Security, "Security & TLS"),
                (ConnectionEditorTab::Ssh, "SSH Tunnel"),
                (ConnectionEditorTab::Advanced, "Advanced"),
            ]
        };
        let selected_idx = tabs.iter().position(|(tab, _)| *tab == editor.active_tab).unwrap_or(0);
        let tab_targets: Vec<ConnectionEditorTab> = tabs.iter().map(|(tab, _)| *tab).collect();
        let tab_bar = TabBar::new("connection-editor-tabs")
            .segmented()
            .small()
            .selected_index(selected_idx)
            .children(tabs.iter().map(|(_, label)| Tab::new().label(*label)))
            .on_click(cx.listener(move |this, idx: &usize, _, cx| {
                if let (Some(editor), Some(&target)) = (&mut this.editor, tab_targets.get(*idx)) {
                    editor.active_tab = target;
                    cx.notify();
                }
            }));

        let mut content = div().flex().flex_col().gap_5().w_full().flex_1().min_h(px(0.));
        match editor.active_tab {
            ConnectionEditorTab::General => {
                if editor.template.driver != UiDriver::MongoDb {
                    content = content.child(self.render_uri_import_group(editor, cx));
                }
                content = content
                    .child(self.render_editor_section(
                        "Database engine",
                        false,
                        self.render_driver_picker(editor, cx),
                        cx,
                    ))
                    .child(self.render_editor_section(
                        "Connection details",
                        true,
                        self.render_field_group(editor, &CORE_KEYS, cx),
                        cx,
                    ));
            }
            ConnectionEditorTab::Security => {
                content = content.child(self.render_security_group(editor, cx));
            }
            ConnectionEditorTab::Ssh if !is_file_or_document => {
                content = content.child(self.render_ssh_group(editor, cx));
            }
            _ => {
                content = content.child(self.render_metadata_group(editor, cx));
            }
        }

        div()
            .flex()
            .flex_col()
            .gap_4()
            .w_full()
            .flex_1()
            .min_h(px(0.))
            .child(div().flex().items_center().child(tab_bar))
            .child(content.pb_4().overflow_y_scrollbar())
            .into_any_element()
    }

    fn render_editor_section(
        &self,
        title: &str,
        with_divider: bool,
        content: AnyElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .when(with_divider, |el| {
                el.pt_4().border_t_1().border_color(cx.theme().border)
            })
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .font_semibold()
                    .child(Label::new(title.to_owned())),
            )
            .child(content)
            .into_any_element()
    }

    fn render_uri_import_group(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut content = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(tokens::radius_md())
            .bg(cx.theme().secondary)
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_size(tokens::text_badge())
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new("Quick import from URL").text_color(cx.theme().muted_foreground)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(Input::new(&editor.uri_input).flex_1())
                    .child(
                        Button::new("parse-connection-uri")
                            .secondary()
                            .small()
                            .icon(LucideIcon::WandSparkles)
                            .label("Parse & Fill")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(editor) = &mut this.editor {
                                    let _ = editor.apply_uri_input(window, cx);
                                }
                                cx.notify();
                            })),
                    ),
            );
        if let Some(err) = &editor.uri_error {
            content = content.child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().danger)
                    .child(Label::new(err.clone()).text_color(cx.theme().danger)),
            );
        }
        content.into_any_element()
    }

    fn render_security_group(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut inner = div().flex().flex_col().gap_3();
        if editor.template.driver == UiDriver::Sqlite {
            inner = inner.child(self.render_sqlite_options(editor, cx));
        } else if editor.template.driver == UiDriver::MongoDb {
            inner = inner.child(Label::new(
                "MongoDB TLS options are read from the URI. Username and password are entered in Connection details.",
            ));
        } else {
            inner = inner
                .child(self.render_labeled_row("TLS mode", self.render_ssl_picker(editor, cx), cx))
                .child(
                    div()
                        .text_size(tokens::text_badge())
                        .text_color(cx.theme().muted_foreground)
                        .child(
                            Label::new("Require is recommended for remote servers.")
                                .text_color(cx.theme().muted_foreground),
                        ),
                )
                .when(
                    matches!(editor.template.driver, UiDriver::Postgres | UiDriver::Mysql),
                    |g| g.child(self.render_labeled_row("Authentication", self.render_auth_options(editor, cx), cx)),
                )
                .child(self.render_field_group(editor, &TLS_KEYS, cx));
        }
        self.render_editor_section("Security & options", true, inner.into_any_element(), cx)
    }

    fn render_ssh_group(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let inner = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.render_ssh_toggle(editor, cx))
            .when(editor.template.ssh_tunnel_enabled, |group| {
                group.child(self.render_field_group(editor, &SSH_KEYS, cx))
            });
        self.render_editor_section("SSH tunnel", true, inner.into_any_element(), cx)
    }

    fn render_metadata_group(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let inner = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.render_labeled_row("Environment", self.render_environment_picker(editor, cx), cx))
            .child(self.render_metadata_options(editor, cx))
            .child(self.render_field_group(editor, &CLOUD_META_KEYS, cx));
        self.render_editor_section("Environment & metadata", true, inner.into_any_element(), cx)
    }

    fn render_labeled_row(&self, title: &str, control: AnyElement, cx: &Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new(title.to_owned()).text_color(cx.theme().muted_foreground)),
            )
            .child(control)
            .into_any_element()
    }

    fn render_field_group(&self, editor: &ConnectionEditor, keys: &[FieldKey], cx: &mut Context<Self>) -> AnyElement {
        let mut fields = div().flex().flex_wrap().gap_4().w_full();
        for key in keys {
            let Some(field) = editor.fields.iter().find(|field| field.key == *key) else {
                continue;
            };
            if !field_visible(field.key, &editor.template) {
                continue;
            }
            let browsable = match field.key {
                FieldKey::Database => editor.template.driver == UiDriver::Sqlite,
                FieldKey::SshPrivateKey
                | FieldKey::SslRootCertPath
                | FieldKey::SslClientCertPath
                | FieldKey::SslClientKeyPath => true,
                _ => false,
            };
            let element = if browsable {
                path_picker::render_path_field(field, editor.template.driver, cx)
            } else {
                render_field(field, editor.template.driver)
            };
            fields = fields.child(element);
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
            ("mongodb", "MongoDB", UiDriver::MongoDb),
        ] {
            let selected = editor.template.driver == driver;
            drivers = drivers.child(
                Button::new(format!("driver-{id}"))
                    .small()
                    .label(label)
                    .when(selected, |button| button.primary())
                    .when(!selected, |button| button.secondary())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.switch_driver(driver, window, cx);
                        }
                        cx.notify();
                    })),
            );
        }
        drivers.into_any_element()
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
                    .small()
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
                    .small()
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
                    .small()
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
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().danger)
                    .text_size(tokens::text_ui())
                    .text_color(cx.theme().danger)
                    .child(Label::new(error).text_color(cx.theme().danger)),
            );
        }
        if editor.error.is_some() && editor.editing_id.is_some() && editor.template.driver != UiDriver::Sqlite {
            let hint = "Test connection uses only the password typed here, not the saved one.";
            feedback = feedback.child(Label::new(hint).text_color(cx.theme().muted_foreground));
        }
        if editor.test_valid && editor.test_matches_current(cx) {
            feedback = feedback.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().success)
                    .text_size(tokens::text_ui())
                    .text_color(cx.theme().success)
                    .child(
                        Label::new("Connection test succeeded for the current form values.")
                            .text_color(cx.theme().success),
                    ),
            );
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
            .justify_between()
            .gap_3()
            .px_3()
            .py_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().warning)
            .child(Label::new("Discard unsaved connection changes?"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("discard-connection-changes")
                            .danger()
                            .small()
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
                            .small()
                            .label("Keep editing")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_discard = false;
                                cx.notify();
                            })),
                    ),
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
            .pt_3()
            .border_t_1()
            .border_color(cx.theme().border)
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

fn render_status_chip(
    icon: AnyElement,
    label: &str,
    color: gpui_kit::Hsla,
    cx: &Context<MigrationShell>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .px_2p5()
        .py_1()
        .rounded(cx.theme().radius)
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .text_size(tokens::text_caption())
        .text_color(color)
        .child(icon)
        .child(label.to_owned())
        .into_any_element()
}
