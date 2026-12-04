use db_pro_core::domain::pg_settings::PgSetting;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    ActiveTheme as _, Disableable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _, Window};

use super::ServerAdminPanel;

const SETTINGS_ROW_CAP: usize = 60;

pub(super) fn render_settings(panel: &ServerAdminPanel, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let mut section = section("Server settings (PostgreSQL)".to_owned());
    if !panel.supports_postgres() {
        return section
            .child(muted(
                format!(
                    "PostgreSQL settings are unavailable for the {} provider.",
                    panel.connection.driver
                ),
                cx,
            ))
            .into_any_element();
    }
    section = section
        .child(muted(
            "Session SET and RESET affect this connection's current session. ALTER SYSTEM is not available here."
                .to_owned(),
            cx,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(300.))
                        .child(Input::new(panel.settings_filter.as_ref().unwrap())),
                )
                .child(
                    Button::new("server-admin-settings-refresh")
                        .secondary()
                        .label(if panel.pg_settings_request.is_some() {
                            "Loading settings…"
                        } else {
                            "Load settings"
                        })
                        .disabled(panel.pg_settings_request.is_some())
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_settings(cx))),
                ),
        );
    if let Some(error) = &panel.settings_error {
        section = section.child(error_label(error, cx));
    }
    if panel.pg_settings_request.is_some() {
        section = section.child(muted("Loading PostgreSQL settings…".to_owned(), cx));
    }
    let Some(snapshot) = &panel.pg_settings else {
        if panel.pg_settings_request.is_none() {
            section = section.child(muted(
                "No settings loaded. Use Load settings to try again.".to_owned(),
                cx,
            ));
        }
        return section.into_any_element();
    };
    section = section.child(muted(
        format!("{} · fetched at {} ms", snapshot.message, snapshot.fetched_at_ms),
        cx,
    ));
    let filter = panel
        .settings_filter
        .as_ref()
        .unwrap()
        .read(cx)
        .value()
        .to_string()
        .to_ascii_lowercase();
    let mut matching_settings = snapshot.settings.iter().filter(|setting| {
        filter.is_empty()
            || setting.name.to_ascii_lowercase().contains(&filter)
            || setting.category.to_ascii_lowercase().contains(&filter)
            || setting.source.to_ascii_lowercase().contains(&filter)
    });
    let settings = matching_settings.by_ref().take(SETTINGS_ROW_CAP).collect::<Vec<_>>();
    let capped = matching_settings.next().is_some();
    if settings.is_empty() {
        section = section.child(muted("No settings match this search.".to_owned(), cx));
    } else if capped {
        section = section.child(muted(
            format!("Showing the first {SETTINGS_ROW_CAP} matching settings."),
            cx,
        ));
    }
    if panel.setting_action_request.is_some() {
        section = section.child(muted("Applying session setting…".to_owned(), cx));
    }
    for setting in settings {
        section = section.child(render_setting(panel, setting, cx));
    }
    section.into_any_element()
}

fn render_setting(panel: &ServerAdminPanel, setting: &PgSetting, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let mut row = div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .p_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Label::new(setting.name.clone()))
                .child(Label::new(format!(
                    "{}: {}",
                    setting.category,
                    setting.display_setting()
                ))),
        )
        .child(muted(
            format!(
                "context={} · source={} · {}",
                setting.context,
                setting.source,
                setting.mutability_reason()
            ),
            cx,
        ));
    if setting.pending_restart {
        row = row.child(
            div()
                .text_color(cx.theme().warning)
                .child(Label::new("Pending restart").text_color(cx.theme().warning)),
        );
    }
    if setting.sensitive {
        row = row.child(
            div()
                .text_color(cx.theme().warning)
                .child(Label::new("Sensitive value redacted").text_color(cx.theme().warning)),
        );
    }
    if let Some(description) = &setting.short_desc {
        row = row.child(muted(description.clone(), cx));
    }
    if setting.session_mutable() && !setting.sensitive {
        if panel.editing_setting.as_deref() == Some(&setting.name) {
            row = row.child(render_setting_editor(panel, setting, cx));
        } else {
            let name = setting.name.clone();
            let value = setting.setting.clone();
            let reset_name = setting.name.clone();
            row = row.child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new(format!("server-admin-edit-{}", setting.name))
                            .secondary()
                            .label("Edit session")
                            .disabled(panel.setting_action_request.is_some())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                start_edit(this, name.clone(), value.clone(), window, cx);
                            })),
                    )
                    .child(
                        Button::new(format!("server-admin-reset-{}", setting.name))
                            .secondary()
                            .label("Reset session")
                            .disabled(panel.setting_action_request.is_some())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.reset_confirmation = Some(reset_name.clone());
                                this.notice = None;
                                cx.notify();
                            })),
                    ),
            );
        }
    }
    if panel.reset_confirmation.as_deref() == Some(&setting.name) {
        row = row.child(render_reset_confirmation(panel, cx));
    }
    row.into_any_element()
}

fn render_setting_editor(
    panel: &ServerAdminPanel,
    setting: &PgSetting,
    cx: &mut Context<ServerAdminPanel>,
) -> AnyElement {
    let mut editor = div().flex().flex_col().gap_2().child(
        div()
            .w(px(320.))
            .child(Input::new(panel.setting_value.as_ref().unwrap())),
    );
    let current_value = panel.setting_value.as_ref().unwrap().read(cx).value().to_string();
    match db_pro_core::domain::pg_settings::preview_session_set(&setting.name, &current_value) {
        Ok(preview) => {
            editor = editor
                .child(div().truncate().child(Label::new(preview.sql)))
                .child(muted(preview.note, cx));
        }
        Err(error) => editor = editor.child(error_label(&error, cx)),
    }
    let setting_name = setting.name.clone();
    editor
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("server-admin-apply-setting")
                        .primary()
                        .label(if panel.setting_action_request.is_some() {
                            "Applying…"
                        } else {
                            "Apply SET"
                        })
                        .disabled(panel.setting_action_request.is_some())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let value = this.setting_value.as_ref().unwrap().read(cx).value().to_string();
                            this.set_session_setting(setting_name.clone(), value, cx);
                        })),
                )
                .child(
                    Button::new("server-admin-cancel-setting-edit")
                        .secondary()
                        .label("Cancel")
                        .disabled(panel.setting_action_request.is_some())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editing_setting = None;
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

fn render_reset_confirmation(panel: &ServerAdminPanel, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let name = panel.reset_confirmation.as_deref().unwrap_or_default();
    div()
        .flex()
        .items_center()
        .gap_2()
        .p_2()
        .border_1()
        .border_color(cx.theme().warning)
        .child(Label::new(format!(
            "Reset {name} for this session to its default value?"
        )))
        .child(
            Button::new("server-admin-confirm-reset")
                .danger()
                .label(if panel.setting_action_request.is_some() {
                    "Resetting…"
                } else {
                    "Confirm reset"
                })
                .disabled(panel.setting_action_request.is_some())
                .on_click(cx.listener(|this, _, _, cx| this.confirm_reset(cx))),
        )
        .child(
            Button::new("server-admin-cancel-reset")
                .secondary()
                .label("Cancel")
                .disabled(panel.setting_action_request.is_some())
                .on_click(cx.listener(|this, _, _, cx| {
                    this.reset_confirmation = None;
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn start_edit(
    panel: &mut ServerAdminPanel,
    name: String,
    value: String,
    window: &mut Window,
    cx: &mut Context<ServerAdminPanel>,
) {
    panel.editing_setting = Some(name);
    panel.reset_confirmation = None;
    panel.notice = None;
    panel
        .setting_value
        .as_ref()
        .unwrap()
        .update(cx, |input, cx| input.set_value(value, window, cx));
    cx.notify();
}

fn section(title: String) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .w_full()
        .child(div().text_size(px(14.)).child(Label::new(title)))
}

fn muted(text: String, cx: &Context<ServerAdminPanel>) -> AnyElement {
    div()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

fn error_label(text: &str, cx: &Context<ServerAdminPanel>) -> AnyElement {
    div()
        .text_color(cx.theme().danger)
        .child(Label::new(text.to_owned()).text_color(cx.theme().danger))
        .into_any_element()
}
