//! Connection editor modal status chip, feedback banners, discard confirmation, and footer actions.

use crate::app::{tokens, ConnectionOperation, MigrationShell};
use crate::connection_editor::ConnectionEditor;
use db_pro_protocol::{UiCommand, UiDriver};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    spinner::Spinner,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

impl MigrationShell {
    pub(super) fn render_inline_test_chip(&self, editor: &ConnectionEditor, cx: &Context<Self>) -> AnyElement {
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

    pub(super) fn render_editor_feedback(
        &self,
        editor: &ConnectionEditor,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let has_error = editor.error.is_some();
        let has_success = editor.test_valid && editor.test_matches_current(cx);
        if !has_error && !has_success && !self.confirm_discard {
            return None;
        }
        let mut feedback = div().flex().flex_col().gap_2().px_5().pb_3();
        if let Some(error) = editor.error.clone() {
            feedback = feedback.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().danger)
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().danger)
                    .child(Label::new(error).text_color(cx.theme().danger)),
            );
        }
        if has_error && editor.editing_id.is_some() && editor.template.driver != UiDriver::Sqlite {
            let hint = "Test connection uses only the password typed here, not the saved one.";
            feedback = feedback.child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new(hint).text_color(cx.theme().muted_foreground)),
            );
        }
        if has_success {
            feedback = feedback.child(
                div()
                    .px_3()
                    .py_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().success)
                    .text_size(tokens::text_caption())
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
        Some(feedback.into_any_element())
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

    pub(super) fn render_editor_footer(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let pending = self.pending_connection.is_some();
        let is_testing = self
            .pending_connection
            .as_ref()
            .is_some_and(|pending| pending.operation == ConnectionOperation::Test);
        let is_saving = self.pending_connection.as_ref().is_some_and(|pending| {
            matches!(
                pending.operation,
                ConnectionOperation::Apply | ConnectionOperation::SaveAndClose
            )
        });
        let palette = crate::app::theme::islands_palette(cx.theme());
        div()
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .w_full()
            .px_4()
            .py_2p5()
            .border_t_1()
            .border_color(palette.island_border)
            .bg(palette.shell_bg)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("connection-editor-help")
                            .ghost()
                            .small()
                            .icon(LucideIcon::Info)
                            .tooltip("Connection Shortcuts & Help")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.welcome_modal = Some(crate::app::islands_modals::WelcomeModal::Help);
                                cx.notify();
                            })),
                    )
                    .child(self.render_test_connection_button(pending, is_testing, cx)),
            )
            .child(self.render_submit_actions(editor, pending, is_saving, cx))
            .into_any_element()
    }

    fn render_test_connection_button(&self, pending: bool, is_testing: bool, cx: &mut Context<Self>) -> AnyElement {
        Button::new("test-connection")
            .ghost()
            .small()
            .label(if is_testing { "Cancel test" } else { "Test Connection" })
            .text_color(cx.theme().link)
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

    fn render_submit_actions(
        &self,
        _editor: &ConnectionEditor,
        pending: bool,
        is_saving: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("cancel-connection-edit")
                    .secondary()
                    .small()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| this.request_close_editor(cx))),
            )
            .child(
                Button::new("apply-connection")
                    .secondary()
                    .small()
                    .label("Apply")
                    .disabled(pending)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.sync_url_only_before_submit(window, cx) {
                            this.submit_connection(ConnectionOperation::Apply, cx);
                        }
                    })),
            )
            .child(
                Button::new("save-connection")
                    .primary()
                    .small()
                    .loading(is_saving)
                    .label("OK")
                    .disabled(pending)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.sync_url_only_before_submit(window, cx) {
                            this.submit_connection(ConnectionOperation::SaveAndClose, cx);
                        }
                    })),
            )
            .into_any_element()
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
