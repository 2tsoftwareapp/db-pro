use crate::app::tokens;
use crate::ui::scoped;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::{Input, InputEvent, Textarea},
    label::Label,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, Window,
};

use super::model::{AgentActivityStatus, AgentContextKind, AgentMessageRole, AgentThreadMessage};
use super::{AgentPanel, InputState, TextareaState};

impl Render for AgentPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);
        let thread = div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .overflow_y_scrollbar()
            .child(self.render_thread(cx));
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w(px(0.))
            .min_h(px(0.))
            .p_3()
            .gap_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(self.render_settings(cx))
            .child(self.render_confirmation(cx))
            .child(thread)
            .child(self.render_composer(cx))
    }
}

impl AgentPanel {
    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_prompt_and_key_inputs(window, cx);
        self.ensure_destructive_input(window, cx);
        self.ensure_patch_draft(window, cx);
    }

    fn ensure_prompt_and_key_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        if let (Some(text), Some(prompt)) = (self.pending_prompt.take(), self.prompt.clone()) {
            prompt.update(cx, |input, cx| input.set_value(text, window, cx));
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
    }

    fn ensure_destructive_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pending_hash = self.pending_confirmation.as_ref().and_then(|pending| {
            (pending.kind == db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive
                && self.requires_typed_destructive_confirmation(pending))
            .then(|| pending.request_hash.clone())
        });
        let Some(hash) = pending_hash else {
            self.destructive_typed_hash = None;
            return;
        };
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
    }

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let (status_text, badge) = match self.provider_configured {
            Some(true) => (
                format!("Active: {}", self.provider_label),
                Tag::success().outline().xsmall().child(self.provider_label.clone()),
            ),
            Some(false) => (
                "Not configured".to_owned(),
                Tag::warning().outline().xsmall().child("Key required"),
            ),
            None if self.loaded => (
                "Waiting for provider status…".to_owned(),
                Tag::secondary().outline().xsmall().child("Pending"),
            ),
            None => (
                "Loading provider status…".to_owned(),
                Tag::secondary().outline().xsmall().child("Loading"),
            ),
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.render_header_title(&status_text, badge, cx))
            .child(self.render_header_actions(cx))
            .into_any_element()
    }

    fn render_header_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                Button::new("agent-new-session")
                    .secondary()
                    .small()
                    .icon(LucideIcon::Plus)
                    .label("New Session")
                    .disabled(self.is_busy())
                    .on_click(cx.listener(|this, _, _, cx| this.start_new_session(cx))),
            )
            .child(
                Button::new("agent-settings")
                    .secondary()
                    .small()
                    .icon(LucideIcon::Settings)
                    .label(if self.settings_open {
                        "Close settings"
                    } else {
                        "Settings"
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_settings(window, cx))),
            )
            .into_any_element()
    }

    fn render_header_title(&self, status: &str, badge: Tag, cx: &Context<Self>) -> AnyElement {
        let subtitle = if self.provider_configured.is_some() && !self.provider_detail.is_empty() {
            format!("{} · {} · {}", self.connection.name, status, self.provider_detail)
        } else {
            format!("{} · {status}", self.connection.name)
        };
        div()
            .flex()
            .flex_col()
            .gap_0p5()
            .min_w(px(0.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(tokens::text_panel_title())
                            .font_semibold()
                            .child(Label::new("Agent")),
                    )
                    .child(badge),
            )
            .child(muted(subtitle, cx))
            .into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1p5();
        if let Some(error) = &self.error {
            feedback = feedback.child(Alert::error("agent-error", error.clone()).small());
        }
        if !self.supports_database_provider() {
            let msg = format!(
                "Agent does not support the {} database provider.",
                self.connection.driver
            );
            feedback = feedback.child(Alert::warning("agent-unsupported", msg).small());
        } else if self.provider_configured == Some(false) {
            feedback = feedback.child(
                Alert::info(
                    "agent-unconfigured",
                    "Configure an OpenAI or Groq API key in Settings to start.",
                )
                .small(),
            );
        }
        if self.active_request_id.is_some() {
            feedback = feedback.child(self.render_active_status(cx));
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        feedback.into_any_element()
    }

    fn render_active_status(&self, cx: &Context<Self>) -> AnyElement {
        let status = if self.pending_confirmation.is_some() {
            "Waiting for your approval…"
        } else if self.cancel_request_id.is_some() {
            "Waiting for cancellation confirmation…"
        } else {
            "Agent is working…"
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_2p5()
            .py_1p5()
            .rounded(cx.theme().radius)
            .bg(cx.theme().secondary)
            .child(Spinner::new().xsmall().color(cx.theme().primary))
            .child(muted(status.to_owned(), cx))
            .into_any_element()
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
                    .small()
                    .label(if busy { "Working…" } else { "Forget key" })
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.forget_api_key(cx))),
            );
        }
        let mut group = GroupBox::new().outline().title("Provider API key").child(muted(
            "Prompts, referenced SQL, schema details, and sampled query rows may be sent to the \
                 configured provider. Keys are stored in the runtime secure secret store."
                .to_owned(),
            cx,
        ));
        if let Some(api_key) = &self.api_key {
            group = group.child(div().w_full().max_w(px(480.)).child(Input::new(api_key)));
        }
        group.child(controls).into_any_element()
    }

    fn render_thread(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.messages.is_empty() && self.activities.is_empty() && self.streaming_text.is_empty() {
            return Empty::new()
                .min_h(px(180.))
                .header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                                Icon::new(LucideIcon::Sparkles)
                                    .size(px(20.))
                                    .text_color(cx.theme().muted_foreground),
                            ),
                        )
                        .title(EmptyTitle::new().child(Label::new("No conversation yet")))
                        .description(EmptyDescription::new().child(Label::new(
                            "Ask Agent to explain queries, inspect schema objects, or draft SQL.",
                        ))),
                )
                .into_any_element();
        }
        let mut thread = div().flex().flex_col().gap_2p5().w_full().pr_2();
        for (index, message) in self.messages.iter().enumerate() {
            thread = thread.child(scoped(("agent-message", index), render_message_card(message, cx)));
        }
        thread = self.append_activities(thread, cx);
        if !self.streaming_text.is_empty() {
            thread = thread.child(render_streaming_card(&self.streaming_text, cx));
        }
        thread.into_any_element()
    }

    fn append_activities(&self, mut thread: gpui_kit::Div, cx: &Context<Self>) -> gpui_kit::Div {
        for (index, activity) in self.activities.iter().enumerate() {
            let tag = match activity.status {
                AgentActivityStatus::Running => Tag::info().outline().xsmall().child("Running"),
                AgentActivityStatus::AwaitingConfirmation => Tag::warning().outline().xsmall().child("Approval"),
                AgentActivityStatus::Success => Tag::success().outline().xsmall().child("Done"),
                AgentActivityStatus::Failed => Tag::danger().outline().xsmall().child("Failed"),
                AgentActivityStatus::Cancelled => Tag::secondary().outline().xsmall().child("Cancelled"),
            };
            thread = thread.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .child(tag)
                    .when(activity.status == AgentActivityStatus::Running, |row| {
                        row.child(Spinner::new().xsmall().color(cx.theme().primary))
                    })
                    .child(scoped(("agent-activity", index), muted(activity.label.clone(), cx))),
            );
        }
        thread
    }

    fn render_composer(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.active_request_id.is_some() || self.pending_confirmation.is_some();
        let can_start = self.supports_database_provider()
            && self.provider_configured == Some(true)
            && !busy
            && self.configure_request.is_none();
        let context_bar = self.render_context_bar(cx);
        let mut input_row = div().flex().items_end().gap_2().w_full();
        if let Some(prompt) = &self.prompt {
            input_row = input_row.child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(Textarea::new(prompt).h(px(88.)).w_full()),
            );
        }
        let mut actions = div().flex().items_center().gap_1p5().flex_shrink_0().child(
            Button::new("agent-send")
                .primary()
                .icon(LucideIcon::Send)
                .label("Send")
                .disabled(!can_start)
                .on_click(cx.listener(|this, _, window, cx| this.submit_prompt(window, cx))),
        );
        if self.active_request_id.is_some() && self.pending_confirmation.is_none() {
            actions = actions.child(
                Button::new("agent-stop")
                    .danger()
                    .icon(LucideIcon::Square)
                    .label("Stop")
                    .disabled(self.cancel_request_id.is_some())
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_run(cx))),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .w_full()
            .p_2()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().colors.table)
            .child(context_bar)
            .child(input_row.child(actions))
            .into_any_element()
    }

    fn render_context_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let agent = cx.weak_entity();
        let add_ctx = Button::new("agent-add-context")
            .ghost()
            .xsmall()
            .icon(LucideIcon::Plus)
            .label("Add Context")
            .dropdown_menu(move |menu: PopupMenu, _, _| build_context_menu(menu, agent.clone()));
        let mut bar = div().flex().flex_wrap().items_center().gap_1().child(add_ctx);
        for (idx, item) in self.attached_contexts.iter().enumerate() {
            let kind = item.kind;
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap_0p5()
                    .child(Tag::info().outline().xsmall().child(item.label.clone()))
                    .child(
                        Button::new(("agent-ctx-remove", idx))
                            .ghost()
                            .xsmall()
                            .icon(LucideIcon::X)
                            .on_click(cx.listener(move |this, _, _, cx| this.remove_attached_context(kind, cx))),
                    ),
            );
        }
        bar.into_any_element()
    }
}

fn build_context_menu(menu: PopupMenu, agent: gpui_kit::WeakEntity<AgentPanel>) -> PopupMenu {
    let items = [
        ("Schema Summary", LucideIcon::Database, AgentContextKind::SchemaSummary),
        ("Active SQL", LucideIcon::Code, AgentContextKind::ActiveSql),
        (
            "Selected Table DDL",
            LucideIcon::Table,
            AgentContextKind::SelectedTableDdl,
        ),
    ];
    items.into_iter().fold(menu, |menu, (label, icon, kind)| {
        let agent = agent.clone();
        menu.item(PopupMenuItem::new(label).icon(icon).on_click(move |_, _, cx| {
            let _ = agent.update(cx, |this, cx| this.attach_context(kind, cx));
        }))
    })
}

fn render_message_card(message: &AgentThreadMessage, cx: &Context<AgentPanel>) -> AnyElement {
    let (badge, bg) = match message.role {
        AgentMessageRole::User => (Tag::secondary().xsmall().child("You"), cx.theme().secondary),
        AgentMessageRole::Assistant => (Tag::info().outline().xsmall().child("Agent"), cx.theme().colors.table),
    };
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .w_full()
        .p_3()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(bg)
        .child(div().flex().items_center().child(badge))
        .child(
            div()
                .text_size(tokens::text_ui())
                .text_color(cx.theme().foreground)
                .child(Label::new(message.content.clone()).text_color(cx.theme().foreground)),
        )
        .into_any_element()
}

fn render_streaming_card(text: &str, cx: &Context<AgentPanel>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .w_full()
        .p_3()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().colors.table)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Tag::info().outline().xsmall().child("Agent"))
                .child(Spinner::new().xsmall().color(cx.theme().primary)),
        )
        .child(
            div()
                .text_size(tokens::text_ui())
                .text_color(cx.theme().foreground)
                .child(Label::new(text.to_owned()).text_color(cx.theme().foreground)),
        )
        .into_any_element()
}

#[track_caller]
pub(super) fn muted(text: String, cx: &Context<AgentPanel>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
