use crate::app::tokens;
use db_pro_core::domain::pg_settings::{PgSetting, PgSettingsSnapshot};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::Input,
    label::Label,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _, Window};

use super::ServerAdminPanel;

const SETTINGS_ROW_CAP: usize = 60;

pub(super) fn render_settings(panel: &ServerAdminPanel, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let mut group = GroupBox::new()
        .outline()
        .title("Server settings (PostgreSQL)")
        .child(muted(
            "Session SET and RESET affect this connection's current session. ALTER SYSTEM is disabled here.".to_owned(),
            cx,
        ))
        .child(render_settings_toolbar(panel, cx));
    if let Some(error) = &panel.settings_error {
        group = group.child(error_alert("server-admin-settings-error", error, cx));
    }
    if panel.pg_settings_request.is_some() {
        group = group.child(spinner_row("Loading PostgreSQL settings…", cx));
    }
    let Some(snapshot) = &panel.pg_settings else {
        if panel.pg_settings_request.is_none() {
            group = group.child(muted(
                "No settings loaded. Use Load settings to query pg_settings.".to_owned(),
                cx,
            ));
        }
        return group.into_any_element();
    };
    append_settings_list(group, panel, snapshot, cx).into_any_element()
}

fn render_settings_toolbar(panel: &ServerAdminPanel, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let loading = panel.pg_settings_request.is_some();
    let mut row = div().flex().flex_wrap().items_center().gap_2();
    if let Some(input) = panel.settings_filter.as_ref() {
        row = row.child(div().w(px(300.)).max_w_full().child(Input::new(input)));
    }
    row.child(
        Button::new("server-admin-settings-refresh")
            .secondary()
            .small()
            .icon(LucideIcon::RefreshCw)
            .label(if loading {
                "Loading settings…"
            } else {
                "Load settings"
            })
            .disabled(loading)
            .on_click(cx.listener(|this, _, _, cx| this.refresh_settings(cx))),
    )
    .into_any_element()
}

fn append_settings_list(
    mut group: GroupBox,
    panel: &ServerAdminPanel,
    snapshot: &PgSettingsSnapshot,
    cx: &mut Context<ServerAdminPanel>,
) -> GroupBox {
    group = group.child(muted(
        format!("{} · fetched in {} ms", snapshot.message, snapshot.fetched_at_ms),
        cx,
    ));
    let filter = panel
        .settings_filter
        .as_ref()
        .map(|input| input.read(cx).value().to_string().to_ascii_lowercase())
        .unwrap_or_default();
    let mut matching = snapshot.settings.iter().filter(|setting| {
        filter.is_empty()
            || setting.name.to_ascii_lowercase().contains(&filter)
            || setting.category.to_ascii_lowercase().contains(&filter)
            || setting.source.to_ascii_lowercase().contains(&filter)
    });
    let settings = matching.by_ref().take(SETTINGS_ROW_CAP).collect::<Vec<_>>();
    let capped = matching.next().is_some();
    if settings.is_empty() {
        group = group.child(muted("No settings match this search.".to_owned(), cx));
    } else if capped {
        group = group.child(muted(
            format!("Showing the first {SETTINGS_ROW_CAP} matching settings."),
            cx,
        ));
    }
    if panel.setting_action_request.is_some() {
        group = group.child(spinner_row("Applying session setting…", cx));
    }
    for setting in settings {
        group = group.child(render_setting(panel, setting, cx));
    }
    group
}

fn render_setting(panel: &ServerAdminPanel, setting: &PgSetting, cx: &mut Context<ServerAdminPanel>) -> AnyElement {
    let mut row = div()
        .flex()
        .flex_col()
        .gap_1()
        .w_full()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().table_row_border)
        .child(render_setting_title_row(setting, cx))
        .child(muted(
            format!(
                "context={} · source={} · {}",
                setting.context,
                setting.source,
                setting.mutability_reason()
            ),
            cx,
        ));
    if let Some(description) = &setting.short_desc {
        row = row.child(muted(description.clone(), cx));
    }
    if setting.session_mutable() && !setting.sensitive {
        row = row.child(render_setting_controls(panel, setting, cx));
    }
    if panel.reset_confirmation.as_deref() == Some(&setting.name) {
        row = row.child(render_reset_confirmation(panel, cx));
    }
    row.into_any_element()
}

fn render_setting_title_row(setting: &PgSetting, cx: &Context<ServerAdminPanel>) -> AnyElement {
    let mut row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(Label::new(setting.name.clone()))
        .child(
            Tag::info()
                .outline()
                .xsmall()
                .child(setting.display_setting().to_owned()),
        )
        .child(Tag::secondary().outline().xsmall().child(setting.category.clone()));
    if setting.pending_restart {
        row = row.child(Tag::warning().outline().xsmall().child("Pending restart"));
    }
    if setting.sensitive {
        row = row.child(
            Tag::warning()
                .outline()
                .xsmall()
                .child("Sensitive")
                .text_color(cx.theme().warning),
        );
    }
    row.into_any_element()
}

fn render_setting_controls(
    panel: &ServerAdminPanel,
    setting: &PgSetting,
    cx: &mut Context<ServerAdminPanel>,
) -> AnyElement {
    if panel.editing_setting.as_deref() == Some(&setting.name) {
        return render_setting_editor(panel, setting, cx);
    }
    let name = setting.name.clone();
    let value = setting.setting.clone();
    let reset_name = setting.name.clone();
    let busy = panel.setting_action_request.is_some();
    div()
        .flex()
        .flex_wrap()
        .gap_1p5()
        .child(
            Button::new(format!("server-admin-edit-{}", setting.name))
                .secondary()
                .small()
                .label("Edit session")
                .disabled(busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    start_edit(this, name.clone(), value.clone(), window, cx);
                })),
        )
        .child(
            Button::new(format!("server-admin-reset-{}", setting.name))
                .ghost()
                .small()
                .label("Reset session")
                .disabled(busy)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.reset_confirmation = Some(reset_name.clone());
                    this.notice = None;
                    cx.notify();
                })),
        )
        .into_any_element()
}

fn render_setting_editor(
    panel: &ServerAdminPanel,
    setting: &PgSetting,
    cx: &mut Context<ServerAdminPanel>,
) -> AnyElement {
    let mut editor = div().flex().flex_col().gap_1p5().pt_1();
    if let Some(input) = panel.setting_value.as_ref() {
        editor = editor.child(div().w(px(320.)).max_w_full().child(Input::new(input)));
        let current_value = input.read(cx).value().to_string();
        match db_pro_core::domain::pg_settings::preview_session_set(&setting.name, &current_value) {
            Ok(preview) => {
                editor = editor
                    .child(
                        div()
                            .truncate()
                            .font_family("monospace")
                            .text_size(tokens::text_caption())
                            .child(Label::new(preview.sql)),
                    )
                    .child(muted(preview.note, cx));
            }
            Err(error) => editor = editor.child(error_alert("server-admin-set-preview-err", &error, cx)),
        }
    }
    let setting_name = setting.name.clone();
    let busy = panel.setting_action_request.is_some();
    editor
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    Button::new("server-admin-apply-setting")
                        .primary()
                        .small()
                        .label(if busy { "Applying…" } else { "Apply SET" })
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(input) = this.setting_value.as_ref() {
                                let value = input.read(cx).value().to_string();
                                this.set_session_setting(setting_name.clone(), value, cx);
                            }
                        })),
                )
                .child(
                    Button::new("server-admin-cancel-setting-edit")
                        .secondary()
                        .small()
                        .label("Cancel")
                        .disabled(busy)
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
    let busy = panel.setting_action_request.is_some();
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .p_2p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().warning)
        .bg(cx.theme().colors.table)
        .child(Label::new(format!(
            "Reset {name} for this session to its default value?"
        )))
        .child(
            Button::new("server-admin-confirm-reset")
                .danger()
                .small()
                .label(if busy { "Resetting…" } else { "Confirm reset" })
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.confirm_reset(cx))),
        )
        .child(
            Button::new("server-admin-cancel-reset")
                .secondary()
                .small()
                .label("Cancel")
                .disabled(busy)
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
    if let Some(input) = panel.setting_value.as_ref() {
        input.update(cx, |input, cx| input.set_value(value, window, cx));
    }
    cx.notify();
}

fn spinner_row(text: &str, cx: &Context<ServerAdminPanel>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(Spinner::new().xsmall().color(cx.theme().primary))
        .child(muted(text.to_owned(), cx))
        .into_any_element()
}

fn muted(text: String, cx: &Context<ServerAdminPanel>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

fn error_alert(id: &'static str, text: &str, _cx: &Context<ServerAdminPanel>) -> AnyElement {
    Alert::error(id, text.to_owned()).small().into_any_element()
}
