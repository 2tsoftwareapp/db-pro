use db_pro_core::domain::agent::AgentToolOutput;
use db_pro_core::domain::agent_workflow::AgentConfirmationKind;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::model::AgentPendingConfirmation;
use super::{AgentPanel, view::muted};

impl AgentPanel {
    pub(super) fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = self.pending_confirmation.as_ref() else {
            return div().into_any_element();
        };
        let destructive = pending.kind == AgentConfirmationKind::RunDestructive;
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .p_3()
            .border_1()
            .border_color(if destructive {
                cx.theme().danger
            } else {
                cx.theme().warning
            })
            .child(Label::new(confirmation_title(pending.kind)))
            .child(muted(format!("Target document: {}", pending.document_id), cx))
            .child(muted(connection_target(&self.connection), cx))
            .child(muted(
                format!(
                    "Target: {} · schema {} · document version {}",
                    pending.connection_id.as_deref().unwrap_or("unknown connection"),
                    pending.schema.as_deref().unwrap_or("default schema"),
                    pending.document_version
                ),
                cx,
            ));

        if !self.confirmation_target_matches(pending) {
            card = card.child(
                div().text_color(cx.theme().warning).child(
                    Label::new("The proposed action does not match this panel's exact connection and document.")
                        .text_color(cx.theme().warning),
                ),
            );
        }
        if let Some(sql) = pending.sql.as_deref().filter(|sql| !sql.trim().is_empty()) {
            card = card.child(muted("Exact SQL to execute".to_owned(), cx)).child(
                div()
                    .max_h(px(168.))
                    .p_2()
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_y_scrollbar()
                    .child(Label::new(sql.to_owned())),
            );
        } else if matches!(
            pending.kind,
            AgentConfirmationKind::RunReadOnly
                | AgentConfirmationKind::RunMutation
                | AgentConfirmationKind::RunDestructive
                | AgentConfirmationKind::RunUnknown
        ) {
            card = card.child(muted("No SQL text was supplied for this proposal.".to_owned(), cx));
        }
        if let Some(AgentToolOutput::PatchPreview { original, proposed, .. }) = pending.preview.as_ref() {
            card = card
                .child(muted("Current SQL".to_owned(), cx))
                .child(preview(original, cx))
                .child(muted("Proposed SQL".to_owned(), cx))
                .child(preview(proposed, cx));
        }
        card = self.render_confirmation_safety(card, pending, cx);

        let mut controls = div().flex().gap_2().flex_wrap();
        let confirm_button = Button::new("agent-confirm-action").label(confirmation_action_label(pending.kind));
        let confirm_button = if destructive {
            confirm_button.danger()
        } else {
            confirm_button.primary()
        };
        controls = controls.child(
            confirm_button
                .disabled(!self.can_approve_confirmation(cx))
                .on_click(cx.listener(|this, _, window, cx| this.confirm_action(true, window, cx))),
        );
        controls = controls.child(
            Button::new("agent-reject-action")
                .secondary()
                .label("Reject")
                .disabled(self.cancel_request_id.is_some())
                .on_click(cx.listener(|this, _, window, cx| this.confirm_action(false, window, cx))),
        );
        card.child(controls).into_any_element()
    }

    fn render_confirmation_safety(
        &self,
        mut card: gpui_kit::Div,
        pending: &AgentPendingConfirmation,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        match pending.kind {
            AgentConfirmationKind::RunReadOnly => {
                card = card.child(muted("Review the exact query before running it.".to_owned(), cx));
            }
            AgentConfirmationKind::RunMutation => {
                card = card.child(div().text_color(cx.theme().warning).child(
                    Label::new("This mutation will modify database data or schema.").text_color(cx.theme().warning),
                ));
            }
            AgentConfirmationKind::RunDestructive => {
                card = card.child(
                    div().text_color(cx.theme().danger).child(
                        Label::new("This action may irreversibly drop or truncate database objects.")
                            .text_color(cx.theme().danger),
                    ),
                );
                card = card.child(
                    Checkbox::new("agent-destructive-ack")
                        .label("I understand this action cannot be undone")
                        .checked(self.destructive_acknowledged)
                        .on_change(cx.listener(|this, value, _, cx| {
                            this.destructive_acknowledged = *value;
                            cx.notify();
                        })),
                );
                if self.requires_typed_destructive_confirmation(pending) {
                    card = card
                        .child(muted("Type DROP to enable execution.".to_owned(), cx))
                        .child(
                            self.destructive_typed
                                .as_ref()
                                .map(|input| div().w(px(220.)).child(Input::new(input)).into_any_element())
                                .unwrap_or_else(|| div().into_any_element()),
                        );
                }
            }
            AgentConfirmationKind::RunUnknown => {
                card = card.child(
                    div().text_color(cx.theme().warning).child(
                        Label::new("SQL classification is unknown. Review it carefully before running.")
                            .text_color(cx.theme().warning),
                    ),
                );
            }
            AgentConfirmationKind::ApplyPatch => {
                if let Some(AgentToolOutput::PatchPreview { original, proposed, .. }) = &pending.preview {
                    let replaced = if original.is_empty() {
                        "(insertion)"
                    } else {
                        original.as_str()
                    };
                    card = card
                        .child(muted("Replaces".to_owned(), cx))
                        .child(Label::new(replaced.to_owned()).text_color(cx.theme().danger))
                        .child(muted("With".to_owned(), cx))
                        .child(Label::new(proposed.clone()).text_color(cx.theme().success));
                }
            }
        }
        card
    }

    fn confirmation_target_matches(&self, pending: &AgentPendingConfirmation) -> bool {
        self.active_run_id == Some(pending.run_id)
            && pending.document_id == self.document.document_id
            && pending.document_version == self.document.document_version
            && pending.connection_id.as_deref() == Some(self.connection.id.as_str())
    }
}

fn confirmation_title(kind: AgentConfirmationKind) -> &'static str {
    match kind {
        AgentConfirmationKind::ApplyPatch => "Apply Agent change?",
        AgentConfirmationKind::RunReadOnly => "Run read-only query?",
        AgentConfirmationKind::RunMutation => "Run mutation?",
        AgentConfirmationKind::RunDestructive => "Execute destructive query?",
        AgentConfirmationKind::RunUnknown => "Run unclassified query?",
    }
}

fn confirmation_action_label(kind: AgentConfirmationKind) -> &'static str {
    match kind {
        AgentConfirmationKind::ApplyPatch => "Apply Change",
        AgentConfirmationKind::RunReadOnly => "Run Query",
        AgentConfirmationKind::RunMutation => "Run Mutation",
        AgentConfirmationKind::RunDestructive => "Execute Destructive Query",
        AgentConfirmationKind::RunUnknown => "Run Unclassified Query",
    }
}

fn connection_target(connection: &db_pro_protocol::UiConnectionSummary) -> String {
    let address = if connection.driver.eq_ignore_ascii_case("SQLite") {
        connection.database.clone()
    } else {
        format!("{}:{} · {}", connection.host, connection.port, connection.database)
    };
    format!(
        "{} · {} · {} · {}",
        connection.name,
        connection.driver,
        address,
        connection.environment.as_label()
    )
}

fn preview(text: &str, cx: &Context<AgentPanel>) -> AnyElement {
    div()
        .max_h(px(132.))
        .p_2()
        .border_1()
        .border_color(cx.theme().border)
        .overflow_y_scrollbar()
        .child(Label::new(text.to_owned()))
        .into_any_element()
}
