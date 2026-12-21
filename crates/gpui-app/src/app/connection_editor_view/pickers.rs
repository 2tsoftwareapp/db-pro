//! Connection editor option pickers (driver, connection type, color, TLS, auth, SSH, SQLite, metadata).

use crate::app::MigrationShell;
use crate::connection_editor::{ConnectionColorTag, ConnectionEditor, SavePasswordMode};
use db_pro_protocol::{UiDriver, UiSslMode};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    tab::{Tab, TabBar},
    ActiveTheme as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

impl MigrationShell {
    pub(super) fn render_driver_picker(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut drivers = div().flex().flex_wrap().gap_1p5();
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

    pub(super) fn render_connection_type_toggle(
        &self,
        editor: &ConnectionEditor,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected_idx = usize::from(editor.url_only_mode);
        TabBar::new("connection-type-mode")
            .segmented()
            .small()
            .selected_index(selected_idx)
            .children([Tab::new().label("Default"), Tab::new().label("URL only")])
            .on_click(cx.listener(|this, idx: &usize, window, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.set_url_only_mode(*idx == 1, window, cx);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn render_save_password_picker(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut modes = div().flex().items_center().gap_1();
        for mode in [SavePasswordMode::Forever, SavePasswordMode::Session] {
            let selected = editor.save_password_mode == mode;
            modes = modes.child(
                Button::new(format!("save-pw-{}", mode.label().to_ascii_lowercase()))
                    .small()
                    .label(mode.label())
                    .when(selected, |b| b.primary())
                    .when(!selected, |b| b.secondary())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.save_password_mode = mode;
                        }
                        cx.notify();
                    })),
            );
        }
        modes.into_any_element()
    }

    pub(super) fn render_color_tag_picker(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div().flex().items_center().gap_1().child(
            div()
                .pr_1()
                .text_size(crate::app::tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child(editor.color_tag.label()),
        );
        for tag in ConnectionColorTag::ALL {
            let selected = editor.color_tag == tag;
            let swatch = tag.swatch_color(cx.theme());
            let ring_color = if selected { cx.theme().ring } else { cx.theme().border };
            let bg = swatch.unwrap_or(cx.theme().secondary);
            row = row.child(
                div()
                    .id(format!("ds-color-tag-{tag:?}"))
                    .w(px(16.))
                    .h(px(16.))
                    .rounded_full()
                    .bg(bg)
                    .border_1()
                    .border_color(ring_color)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.color_tag = tag;
                        }
                        cx.notify();
                    })),
            );
        }
        row.into_any_element()
    }

    pub(super) fn render_ssl_picker(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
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

    pub(super) fn render_environment_picker(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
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

    pub(super) fn render_ssh_toggle(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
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

    pub(super) fn render_sqlite_options(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        Checkbox::new("connection-create-if-missing")
            .label("Create SQLite database file if missing")
            .checked(editor.template.create_if_missing)
            .on_change(cx.listener(|this, value, _, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.template.create_if_missing = *value;
                }
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn render_auth_options(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut options = div().flex().flex_wrap().gap_2();
        for auth in [("password", "User & Password"), ("ephemeral_token", "Ephemeral token")] {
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

    pub(super) fn render_metadata_options(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_4()
            .child(
                Checkbox::new("connection-readonly")
                    .label("Read-only")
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
}
