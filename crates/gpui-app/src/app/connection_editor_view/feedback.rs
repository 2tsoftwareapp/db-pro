//! Test result banner, discard confirmation, and the dialog's footer.

use super::parts::button_label;
use crate::app::islands_welcome_center::secondary_button;
use crate::app::theme::error_accent;
use crate::app::{tokens, ConnectionOperation, MigrationShell};
use crate::connection_editor::{ConnectionEditor, ConnectionEditorTab};
use db_pro_protocol::{UiCommand, UiDriver};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    spinner::Spinner,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, AnyElement, Context, Hsla, IntoElement as _, ParentElement as _, Styled as _};

impl MigrationShell {
    /// The outcome of the last test or save, shown above the active tab.
    pub(super) fn render_editor_result(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(error) = editor.error.clone() {
            let hint = (editor.editing_id.is_some() && editor.template.driver != UiDriver::Sqlite)
                .then(|| "Test connection uses only the password typed here, not the saved one.".to_owned());
            let actions = self.render_error_actions(cx);
            return Some(result_banner(
                LucideIcon::CircleX,
                error_accent(cx.theme()),
                "Connection problem",
                error,
                hint,
                Some(actions),
                cx,
            ));
        }
        (editor.test_valid && editor.test_matches_current(cx)).then(|| {
            result_banner(
                LucideIcon::CircleCheck,
                cx.theme().success,
                "Connection succeeded",
                "The test passed for the current form values.".to_owned(),
                None,
                None,
                cx,
            )
        })
    }

    /// Ways out of a failed test, offered inside the error banner.
    fn render_error_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .gap_2()
            .pt_2()
            .text_color(cx.theme().foreground)
            .child(
                Button::new("error-review-host")
                    .outline()
                    .small()
                    .h_7()
                    .bg(cx.theme().secondary)
                    .icon(LucideIcon::MapPinPen)
                    .child(button_label("Review Host"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.active_tab = ConnectionEditorTab::General;
                        }
                        cx.notify();
                    })),
            )
            .child(
                Button::new("error-retry-test")
                    .outline()
                    .small()
                    .h_7()
                    .bg(cx.theme().secondary)
                    .border_color(error_accent(cx.theme()).opacity(0.4))
                    .text_color(error_accent(cx.theme()))
                    .icon(LucideIcon::RefreshCw)
                    .child(button_label("Retry Test"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.pending_connection.is_none() && this.sync_url_only_before_submit(window, cx) {
                            this.submit_connection(ConnectionOperation::Test, cx);
                        }
                    })),
            )
            .into_any_element()
    }

    pub(super) fn render_discard_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_6()
            .py_2()
            .border_t_1()
            .border_color(cx.theme().warning)
            .text_size(tokens::welcome_ui())
            .child("Discard unsaved connection changes?")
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

    pub(super) fn render_editor_footer(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let pending = self.pending_connection.is_some();
        let is_testing = self
            .pending_connection
            .as_ref()
            .is_some_and(|pending| pending.operation == ConnectionOperation::Test);
        let is_saving = pending && !is_testing;
        div()
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .w_full()
            .px_6()
            .py_4()
            .bg(cx.theme().secondary)
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.render_test_connection_button(pending, is_testing, cx))
                    .children(self.render_test_status(editor, is_testing, cx)),
            )
            .child(self.render_submit_actions(pending, is_saving, cx))
            .into_any_element()
    }

    fn render_test_status(
        &self,
        editor: &ConnectionEditor,
        is_testing: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let (icon, label, color) = if is_testing {
            let spinner = Spinner::new().xsmall().color(cx.theme().primary).into_any_element();
            (spinner, "Testing connection\u{2026}", cx.theme().foreground)
        } else if editor.test_valid && editor.test_matches_current(cx) {
            let icon = Icon::new(LucideIcon::CircleCheck)
                .xsmall()
                .text_color(cx.theme().success);
            (icon.into_any_element(), "Verified", cx.theme().success)
        } else if editor.error.is_some() {
            let icon = Icon::new(LucideIcon::CircleX)
                .xsmall()
                .text_color(error_accent(cx.theme()));
            (icon.into_any_element(), "Check required", error_accent(cx.theme()))
        } else {
            return None;
        };
        Some(render_status_chip(icon, label, color, cx))
    }

    fn render_test_connection_button(&self, pending: bool, is_testing: bool, cx: &mut Context<Self>) -> AnyElement {
        secondary_button("test-connection", cx)
            .text_size(tokens::welcome_caption())
            .icon(Icon::new(LucideIcon::Activity).text_color(cx.theme().info))
            .child(button_label(if is_testing { "Cancel test" } else { "Test Connection" }))
            .disabled(pending && !is_testing)
            .on_click(cx.listener(|this, _, window, cx| {
                if let Some(pending) = this
                    .pending_connection
                    .as_ref()
                    .filter(|p| p.operation == ConnectionOperation::Test)
                {
                    let request_id = pending.request_id;
                    this.pending_connection = None;
                    let _ = this.bridge.send(UiCommand::CancelTestConnection { request_id });
                    if let Some(editor) = &mut this.editor {
                        editor.test_valid = false;
                    }
                    cx.notify();
                    return;
                }
                if this.sync_url_only_before_submit(window, cx) {
                    this.submit_connection(ConnectionOperation::Test, cx);
                }
            }))
            .into_any_element()
    }

    fn render_submit_actions(&self, pending: bool, is_saving: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("cancel-connection-edit")
                    .ghost()
                    .h_9()
                    .px_4()
                    .rounded(cx.theme().radius_lg)
                    .text_size(tokens::welcome_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(button_label("Cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.request_close_editor(cx))),
            )
            .child(
                Button::new("save-connection")
                    .primary()
                    .h_9()
                    .px_4()
                    .rounded(cx.theme().radius_lg)
                    .text_size(tokens::welcome_caption())
                    .icon(LucideIcon::Check)
                    .loading(is_saving)
                    .child(button_label("Save"))
                    .disabled(pending)
                    .on_click(cx.listener(|this, _, window, cx| this.save_connection_editor(window, cx))),
            )
            .into_any_element()
    }

    pub(super) fn save_connection_editor(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        if !self.confirm_discard && self.pending_connection.is_none() && self.sync_url_only_before_submit(window, cx) {
            self.submit_connection(ConnectionOperation::SaveAndClose, cx);
        }
    }

    fn sync_url_only_before_submit(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) -> bool {
        let Some(editor) = &mut self.editor else {
            return false;
        };
        if !editor.url_only_mode {
            return true;
        }
        if let Err(err) = editor.apply_uri_input(window, cx) {
            editor.error = Some(err);
            cx.notify();
            return false;
        }
        true
    }
}

fn result_banner(
    icon: LucideIcon,
    accent: Hsla,
    title: &'static str,
    detail: String,
    hint: Option<String>,
    actions: Option<AnyElement>,
    cx: &Context<MigrationShell>,
) -> AnyElement {
    div()
        .flex()
        .gap_2()
        .p_3()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(accent.opacity(0.4))
        .bg(accent.opacity(0.1))
        .text_size(tokens::welcome_ui())
        .line_height(tokens::dialog_line_body())
        .child(Icon::new(icon).small().text_color(accent))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(tokens::welcome_caption())
                        .font_medium()
                        .text_color(accent)
                        .child(title),
                )
                .child(detail)
                .when_some(hint, |view, hint| {
                    view.child(div().text_color(cx.theme().muted_foreground).child(hint))
                })
                .children(actions),
        )
        .into_any_element()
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
        .gap_1()
        .px_2()
        .py_1()
        .rounded(cx.theme().radius)
        .bg(color.opacity(0.15))
        .border_1()
        .border_color(color.opacity(0.3))
        .font_family(cx.theme().mono_font_family.clone())
        .text_size(tokens::welcome_caption())
        .line_height(tokens::dialog_line_caption())
        .text_color(color)
        .child(icon)
        .child(label.to_owned())
        .into_any_element()
}
