use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, Textarea},
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px,
};

use super::model::{AgentActivityStatus, AgentMessageRole};
use super::{AgentPanel, InputState, TextareaState};

impl Render for AgentPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_settings(cx))
            .child(self.render_confirmation(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_thread(cx)),
            )
            .child(self.render_composer(cx))
    }
}

impl AgentPanel {
    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.prompt.is_none() {
            let prompt = cx.new(|cx| TextareaState::new(window, cx).placeholder("Ask Agent about this connection…"));
            let subscription = cx.subscribe(&prompt, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            self.prompt = Some(prompt);
            self.input_subscriptions.push(subscription);
        }
        if self.settings_open && self.api_key.is_none() {
            let api_key = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("OpenAI or Groq API key")
                    .masked(true)
            });
            let subscription = cx.subscribe(&api_key, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            });
            self.api_key = Some(api_key);
            self.input_subscriptions.push(subscription);
        }

        let pending_hash = self.pending_confirmation.as_ref().and_then(|pending| {
            (pending.kind == db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive
                && self.requires_typed_destructive_confirmation(pending))
            .then(|| pending.request_hash.clone())
        });
        if let Some(hash) = pending_hash {
            if self.destructive_typed.is_none() {
                let typed = cx.new(|cx| InputState::new(window, cx).placeholder("Type DROP"));
                let subscription = cx.subscribe(&typed, |_, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                });
                self.destructive_typed = Some(typed);
                self.input_subscriptions.push(subscription);
            }
            if self.destructive_typed_hash.as_deref() != Some(hash.as_str()) {
                if let Some(input) = self.destructive_typed.clone() {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
                self.destructive_typed_hash = Some(hash);
            }
        } else {
            self.destructive_typed_hash = None;
        }
    }

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let provider_status = match self.provider_configured {
            Some(true) => format!("Active: {}", self.provider_label),
            Some(false) => "Not configured".to_owned(),
            None if self.loaded => "Waiting for provider status…".to_owned(),
            None => "Loading provider status…".to_owned(),
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_size(px(16.)).child(Label::new("Agent")))
                    .child(muted(format!("{} · {}", self.connection.name, provider_status), cx))
                    .when(
                        self.provider_configured.is_some() && !self.provider_detail.is_empty(),
                        |this| this.child(muted(self.provider_detail.clone(), cx)),
                    ),
            )
            .child(
                Button::new("agent-settings")
                    .secondary()
                    .label(if self.settings_open {
                        "Close settings"
                    } else {
                        "Settings"
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_settings(window, cx))),
            )
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1();
        if let Some(error) = &self.error {
            feedback = feedback.child(
                div()
                    .text_color(cx.theme().danger)
                    .child(Label::new(error.clone()).text_color(cx.theme().danger)),
            );
        }
        if !self.supports_database_provider() {
            feedback = feedback.child(
                div().text_color(cx.theme().warning).child(
                    Label::new(format!(
                        "Agent does not support the {} database provider.",
                        self.connection.driver
                    ))
                    .text_color(cx.theme().warning),
                ),
            );
        } else if self.provider_configured == Some(false) {
            feedback = feedback.child(muted(
                "Configure an OpenAI or Groq API key in Settings to start.".to_owned(),
                cx,
            ));
        }
        if self.active_request_id.is_some() {
            let status = if self.pending_confirmation.is_some() {
                "Waiting for your approval…"
            } else if self.cancel_request_id.is_some() {
                "Waiting for cancellation confirmation…"
            } else {
                "Agent is working…"
            };
            feedback = feedback.child(muted(status.to_owned(), cx));
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        feedback.into_any_element()
    }

    fn render_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.settings_open {
            return div().into_any_element();
        }
        let busy = self.configure_request.is_some();
        let key_present = self
            .api_key
            .as_ref()
            .is_some_and(|input| !input.read(cx).value().trim().is_empty());
        let mut settings = section("API key".to_owned())
            .child(muted(
                "Prompts, referenced SQL, schema details, and sampled query rows may be sent to the configured provider. The key is stored by the runtime secure secret store.".to_owned(),
                cx,
            ));
        if let Some(api_key) = &self.api_key {
            settings = settings.child(div().w_full().child(Input::new(api_key)));
        }
        let mut controls = div().flex().items_center().gap_2().flex_wrap().child(
            Button::new("agent-save-key")
                .primary()
                .label(if busy { "Saving…" } else { "Save key" })
                .disabled(busy || !key_present)
                .on_click(cx.listener(|this, _, window, cx| this.save_api_key(window, cx))),
        );
        if self.provider_configured != Some(false) && !key_present {
            controls = controls.child(
                Button::new("agent-forget-key")
                    .danger()
                    .label(if busy { "Working…" } else { "Forget key" })
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.forget_api_key(cx))),
            );
        }
        settings = settings.child(controls);
        settings.into_any_element()
    }

    fn render_thread(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.messages.is_empty() && self.activities.is_empty() && self.streaming_text.is_empty() {
            return section("Agent thread".to_owned())
                .child(muted(
                    "No messages yet. Ask Agent about this connection.".to_owned(),
                    cx,
                ))
                .into_any_element();
        }
        let mut thread = div().flex().flex_col().gap_3().w_full();
        for message in &self.messages {
            let (label, color) = match message.role {
                AgentMessageRole::User => ("You", cx.theme().foreground),
                AgentMessageRole::Assistant => ("Agent", cx.theme().accent),
            };
            thread = thread.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .p_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(Label::new(label))
                    .child(
                        div()
                            .text_color(color)
                            .child(Label::new(message.content.clone()).text_color(color)),
                    ),
            );
        }
        for activity in &self.activities {
            let status = match activity.status {
                AgentActivityStatus::Running => "Running",
                AgentActivityStatus::AwaitingConfirmation => "Needs approval",
                AgentActivityStatus::Success => "Done",
                AgentActivityStatus::Failed => "Failed",
                AgentActivityStatus::Cancelled => "Cancelled",
            };
            thread = thread.child(muted(format!("{status} · {}", activity.label), cx));
        }
        if !self.streaming_text.is_empty() {
            thread = thread.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(Label::new("Agent"))
                    .child(
                        div()
                            .text_color(cx.theme().foreground)
                            .child(Label::new(self.streaming_text.clone()).text_color(cx.theme().foreground)),
                    ),
            );
        }
        thread.into_any_element()
    }

    fn render_composer(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.active_request_id.is_some() || self.pending_confirmation.is_some();
        let can_start = self.supports_database_provider()
            && self.provider_configured == Some(true)
            && !busy
            && self.configure_request.is_none();
        let mut composer = div().flex().items_end().gap_2();
        if let Some(prompt) = &self.prompt {
            composer = composer.child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .p_2()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(Textarea::new(prompt).h(px(92.)).w_full()),
            );
        }
        composer = composer.child(
            Button::new("agent-send")
                .primary()
                .label("Send")
                .disabled(!can_start)
                .on_click(cx.listener(|this, _, window, cx| this.submit_prompt(window, cx))),
        );
        if self.active_request_id.is_some() && self.pending_confirmation.is_none() {
            composer = composer.child(
                Button::new("agent-stop")
                    .danger()
                    .label("Stop")
                    .disabled(self.cancel_request_id.is_some())
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_run(cx))),
            );
        }
        composer.into_any_element()
    }
}

pub(super) fn section(title: String) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_size(px(14.)).child(Label::new(title)))
}

pub(super) fn muted(text: String, cx: &Context<AgentPanel>) -> AnyElement {
    div()
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
