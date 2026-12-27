use crate::app::tokens;
use db_pro_core::domain::agent::AgentToolOutput;
use db_pro_core::domain::agent_workflow::AgentConfirmationKind;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Input, Textarea},
    label::Label,
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, px, AnyElement, AppContext as _, Context, IntoElement, ParentElement as _, Styled as _, Window};

use super::model::AgentPendingConfirmation;
use super::{view::muted, AgentPanel, TextareaState};

impl AgentPanel {
    /// (Re)seeds the editable SQL draft whenever a new `ApplyPatch` proposal arrives, so a draft
    /// never carries edits left over from an earlier, unrelated proposal.
    pub(super) fn ensure_patch_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_confirmation.clone() else {
            return;
        };
        if pending.kind != AgentConfirmationKind::ApplyPatch {
            return;
        }
        if self.patch_draft.is_some()
            && self.patch_draft_run_id == Some(pending.run_id)
            && self.patch_draft_request_hash.as_deref() == Some(pending.request_hash.as_str())
        {
            return;
        }
        let Some(AgentToolOutput::PatchPreview { proposed, .. }) = pending.preview.as_ref() else {
            return;
        };
        let draft = cx.new(|cx| TextareaState::new(window, cx).rows(10).default_value(proposed.clone()));
        self.patch_draft = Some(draft);
        self.patch_draft_run_id = Some(pending.run_id);
        self.patch_draft_request_hash = Some(pending.request_hash.clone());
    }

    /// Opens the (possibly user-edited) draft SQL as a new query tab, never the active one, and
    /// otherwise never auto-runs it; the Agent tool call itself is reported as not applied.
    /// Leaves the confirmation (and the user's edits) in place if there is nowhere to open the
    /// draft, or nothing worth opening, instead of silently discarding it.
    pub(super) fn insert_patch_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sql) = self
            .patch_draft
            .as_ref()
            .map(|draft| draft.read(cx).value().to_string())
            .filter(|sql| !sql.trim().is_empty())
        else {
            self.error = Some("The draft is empty. Add some SQL before inserting it.".to_owned());
            cx.notify();
            return;
        };
        let Some(query) = self.query.clone() else {
            self.error = Some("No query editor is attached to insert the draft into.".to_owned());
            cx.notify();
            return;
        };
        query.update(cx, |workbench, cx| workbench.open_sql(&sql, window, cx));
        self.error = None;
        self.notice = Some("Draft SQL inserted into a new query tab. Review it, then run it explicitly.".to_owned());
        self.confirm_action(false, window, cx);
    }

    pub(super) fn discard_patch_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.notice = Some("Draft discarded.".to_owned());
        self.confirm_action(false, window, cx);
    }
}

impl AgentPanel {
    pub(super) fn render_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(pending) = self.pending_confirmation.as_ref() else {
            return div().into_any_element();
        };
        let destructive = pending.kind == AgentConfirmationKind::RunDestructive;
        let mut card = div()
            .flex()
            .flex_col()
            .gap_2p5()
            .w_full()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(if destructive {
                cx.theme().danger
            } else {
                cx.theme().warning
            })
            .bg(cx.theme().colors.table)
            .child(confirmation_header(pending, destructive))
            .child(confirmation_metadata(pending, &self.connection, cx));

        if !self.confirmation_target_matches(pending) {
            card = card.child(
                Alert::warning(
                    "agent-target-mismatch",
                    "The proposed action does not match this panel's exact connection and document.",
                )
                .small(),
            );
        }
        card = append_sql_and_patch_previews(card, pending, cx);
        card = self.render_confirmation_safety(card, pending, cx);
        card.child(self.render_confirmation_actions(pending, destructive, cx))
            .into_any_element()
    }

    fn render_confirmation_actions(
        &self,
        pending: &AgentPendingConfirmation,
        destructive: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if pending.kind == AgentConfirmationKind::ApplyPatch {
            return div()
                .flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .child(
                    Button::new("agent-insert-draft")
                        .primary()
                        .label("Insert into editor")
                        .disabled(self.patch_draft.is_none())
                        .on_click(cx.listener(|this, _, window, cx| this.insert_patch_draft(window, cx))),
                )
                .child(
                    Button::new("agent-discard-draft")
                        .secondary()
                        .label("Discard")
                        .on_click(cx.listener(|this, _, window, cx| this.discard_patch_draft(window, cx))),
                )
                .into_any_element();
        }
        let confirm_button = Button::new("agent-confirm-action").label(confirmation_action_label(pending.kind));
        let confirm_button = if destructive {
            confirm_button.danger()
        } else {
            confirm_button.primary()
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .child(
                confirm_button
                    .disabled(!self.can_approve_confirmation(cx))
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_action(true, window, cx))),
            )
            .child(
                Button::new("agent-reject-action")
                    .secondary()
                    .label("Reject")
                    .disabled(self.cancel_request_id.is_some())
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_action(false, window, cx))),
            )
            .into_any_element()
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
                card = card.child(
                    Alert::warning(
                        "agent-mutation-warn",
                        "This mutation will modify database data or schema.",
                    )
                    .small(),
                );
            }
            AgentConfirmationKind::RunDestructive => {
                card = self.append_destructive_controls(card, pending, cx);
            }
            AgentConfirmationKind::RunUnknown => {
                card = card.child(
                    Alert::warning(
                        "agent-unknown-warn",
                        "SQL classification is unknown. Review it carefully before running.",
                    )
                    .small(),
                );
            }
            AgentConfirmationKind::ApplyPatch => {
                card = append_patch_summary(card, self, cx);
            }
        }
        card
    }

    fn append_destructive_controls(
        &self,
        mut card: gpui_kit::Div,
        pending: &AgentPendingConfirmation,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        card = card
            .child(
                Alert::error(
                    "agent-destructive-warn",
                    "This action may irreversibly drop or truncate database objects.",
                )
                .small(),
            )
            .child(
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
        card
    }

    fn confirmation_target_matches(&self, pending: &AgentPendingConfirmation) -> bool {
        self.active_run_id == Some(pending.run_id)
            && pending.document_id == self.document.document_id
            && pending.document_version == self.document.document_version
            && pending.connection_id.as_deref() == Some(self.connection.id.as_str())
    }
}

fn confirmation_header(pending: &AgentPendingConfirmation, destructive: bool) -> AnyElement {
    let badge = if pending.kind == AgentConfirmationKind::ApplyPatch {
        Tag::warning().outline().xsmall().child("Unexecuted AI draft")
    } else if destructive {
        Tag::danger().outline().xsmall().child("Destructive")
    } else {
        Tag::warning().outline().xsmall().child("Approval required")
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .flex_wrap()
        .child(badge)
        .child(
            div()
                .text_size(tokens::text_body())
                .font_semibold()
                .child(Label::new(confirmation_title(pending.kind))),
        )
        .into_any_element()
}

fn confirmation_metadata(
    pending: &AgentPendingConfirmation,
    connection: &db_pro_protocol::UiConnectionSummary,
    cx: &Context<AgentPanel>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(muted(format!("Target document: {}", pending.document_id), cx))
        .child(muted(connection_target(connection), cx))
        .child(muted(
            format!(
                "Target: {} · schema {} · document version {}",
                pending.connection_id.as_deref().unwrap_or("unknown connection"),
                pending.schema.as_deref().unwrap_or("default schema"),
                pending.document_version
            ),
            cx,
        ))
        .into_any_element()
}

fn append_sql_and_patch_previews(
    mut card: gpui_kit::Div,
    pending: &AgentPendingConfirmation,
    cx: &Context<AgentPanel>,
) -> gpui_kit::Div {
    if let Some(sql) = pending.sql.as_deref().filter(|sql| !sql.trim().is_empty()) {
        card = card
            .child(muted("Exact SQL to execute".to_owned(), cx))
            .child(code_preview(sql, px(168.), cx));
    } else if matches!(
        pending.kind,
        AgentConfirmationKind::RunReadOnly
            | AgentConfirmationKind::RunMutation
            | AgentConfirmationKind::RunDestructive
            | AgentConfirmationKind::RunUnknown
    ) {
        card = card.child(muted("No SQL text was supplied for this proposal.".to_owned(), cx));
    }
    if pending.kind != AgentConfirmationKind::ApplyPatch {
        if let Some(AgentToolOutput::PatchPreview { original, proposed, .. }) = pending.preview.as_ref() {
            card = card
                .child(muted("Current SQL".to_owned(), cx))
                .child(code_preview(original, px(132.), cx))
                .child(muted("Proposed SQL".to_owned(), cx))
                .child(code_preview(proposed, px(132.), cx));
        }
    }
    card
}

fn append_patch_summary(mut card: gpui_kit::Div, agent: &AgentPanel, cx: &Context<AgentPanel>) -> gpui_kit::Div {
    let Some(pending) = agent.pending_confirmation.as_ref() else {
        return card;
    };
    if let Some(AgentToolOutput::PatchPreview { original, .. }) = &pending.preview {
        if !original.trim().is_empty() {
            card = card
                .child(muted("Original query".to_owned(), cx))
                .child(code_preview(original, px(96.), cx));
        }
    }
    card = card.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .child(muted("AI-generated SQL draft (editable · not executed)".to_owned(), cx))
            .child(Tag::warning().outline().xsmall().child("Not run")),
    );
    card = match agent.patch_draft.as_ref() {
        Some(draft) => card.child(div().w_full().child(Textarea::new(draft))),
        None if matches!(pending.preview, Some(AgentToolOutput::PatchPreview { .. })) => {
            card.child(muted("Preparing the editable draft…".to_owned(), cx))
        }
        None => card.child(muted(
            "No editable draft is available for this proposal.".to_owned(),
            cx,
        )),
    };
    card.child(muted(
        "Drafts are never executed automatically. Insert into the editor and run it explicitly.".to_owned(),
        cx,
    ))
}

#[track_caller]
fn code_preview(text: &str, max_height: gpui_kit::Pixels, cx: &Context<AgentPanel>) -> AnyElement {
    div()
        .max_h(max_height)
        .w_full()
        .p_2()
        .rounded(cx.theme().radius)
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .overflow_y_scrollbar()
        .font_family("monospace")
        .text_size(tokens::text_caption())
        .child(Label::new(text.to_owned()).text_color(cx.theme().foreground))
        .into_any_element()
}

fn confirmation_title(kind: AgentConfirmationKind) -> &'static str {
    match kind {
        AgentConfirmationKind::ApplyPatch => "NL-to-SQL draft review",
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
