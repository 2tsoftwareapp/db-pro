//! Agent thread presentation and intent collection.
use super::agent_workflow_state::{
    AgentUiActivity, AgentUiActivityStatus, AgentUiConfirmation, AgentUiSession, AgentUiToolResult,
};
use super::*;
use crate::components::button::{Button, ButtonSize, ButtonVariant};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum AgentThreadAction {
    Submit(String),
    OpenResult(String),
    Retry,
    Confirm(bool),
    /// Reveal older messages beyond the visible tail cap (#394).
    LoadEarlier,
}

pub(super) struct AgentThreadSurfaceContext<'a> {
    pub(super) theme: DbProTheme,
    pub(super) document_id: &'a str,
    pub(super) session: &'a AgentUiSession,
}

impl AgentThreadSurfaceContext<'_> {
    // cc-scan:allow COMPLEXITY — classifier/dispatch ladder — one case per branch
    pub(super) fn draw(&self, ui: &mut egui::Ui) -> Vec<AgentThreadAction> {
        let mut actions = Vec::new();
        // The thread's child ui is already bounded — the composer is pinned
        // bottom by the caller — so the scroll just takes what remains minus
        // the trailing separator row.
        let messages_height = (ui.available_height() - 18.0).max(40.0);
        let thread_scroll = ScrollArea::new(self.theme)
            .id_salt("agent-thread-scroll")
            .max_height(messages_height)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show_with_output(ui, |ui| {
                if self.session.messages.is_empty()
                    && self.session.activities.is_empty()
                    && self.session.streaming_text.is_empty()
                    && self.session.pending_confirmation.is_none()
                {
                    if let Some(prompt) = self.draw_empty_state(ui) {
                        actions.push(AgentThreadAction::Submit(prompt));
                    }
                }
                if let Some(action) = self.draw_messages(ui) {
                    actions.push(action);
                }
                if let Some(call_id) = self.draw_activities(ui, &self.session.activities, &self.session.tool_results) {
                    actions.push(AgentThreadAction::OpenResult(call_id));
                }
                if let Some(pending) = self.session.pending_confirmation.as_ref() {
                    if let Some(action) = self.draw_confirmation(ui, pending) {
                        actions.push(action);
                    }
                }
                if self.session.state == db_pro_core::domain::agent::AgentSessionState::Failed && self.draw_retry(ui) {
                    actions.push(AgentThreadAction::Retry);
                }
                if self.session.pending_confirmation.is_some() {
                    self.draw_waiting_for_approval(ui);
                } else if self.session.request_id.is_some() || self.session.active_run_id.is_some() {
                    self.draw_thinking(ui);
                }
            });
        crate::components::name_scroll_bars(ui.ctx(), thread_scroll.id, "Agent thread");
        ui.add_space(SPACE_XS);
        Separator::horizontal(self.theme).show(ui);
        ui.add_space(SPACE_XS);
        actions
    }

    fn draw_empty_state(&self, ui: &mut egui::Ui) -> Option<String> {
        ui.add_space(18.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(char::from(Icon::Bot).to_string())
                    .font(font_icon(ICON_XL))
                    .color(self.theme.accent),
            );
            ui.add_space(6.0);
            ui.label(RichText::new("Database Agent").strong().color(self.theme.text_primary));
            ui.label(
                RichText::new("Ask for schema info, propose SQL edits, or run safe queries.")
                    .small()
                    .color(self.theme.text_secondary),
            );
        });
        ui.add_space(18.0);
        for suggestion in [
            "Show me the schema overview",
            "Count rows in the active table",
            "Explain query performance",
        ] {
            if Button::new(self.theme)
                .icon(Icon::WandSparkles)
                .text(suggestion)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .show(ui)
                .clicked()
            {
                return Some(suggestion.to_owned());
            }
        }
        None
    }

    /// Render only the newest `visible_message_limit` messages — long sessions
    /// otherwise rebuild every message widget each frame (#394). Older ones
    /// are reachable through "Load earlier".
    fn draw_messages(&self, ui: &mut egui::Ui) -> Option<AgentThreadAction> {
        let mut action = None;
        let total = self.session.messages.len();
        let hidden = total.saturating_sub(self.session.visible_message_limit.max(1));
        if hidden > 0 {
            if Button::new(self.theme)
                .icon(Icon::ChevronUp)
                .text(format!(
                    "Load {hidden} earlier message{}",
                    if hidden == 1 { "" } else { "s" }
                ))
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .show(ui)
                .clicked()
            {
                action = Some(AgentThreadAction::LoadEarlier);
            }
            ui.add_space(SPACE_XS);
        }
        for message in &self.session.messages[hidden..] {
            let is_user = message.role == AgentRole::User;
            ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
                agent_message_frame(self.theme, is_user).show(ui, |ui| {
                    ui.label(RichText::new(message.content.clone()).color(self.theme.text_primary));
                });
            });
            ui.add_space(SPACE_XS);
        }
        if !self.session.streaming_text.is_empty() {
            agent_message_frame(self.theme, false).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = crate::tokens::ICON_TEXT_GAP;
                    ui.label(
                        RichText::new(char::from(Icon::Sparkles).to_string())
                            .font(font_icon(ICON_XS))
                            .color(self.theme.accent),
                    );
                    ui.label(
                        RichText::new("Agent")
                            .font(font_caption())
                            .strong()
                            .color(self.theme.accent),
                    );
                });
                ui.label(RichText::new(&self.session.streaming_text).color(self.theme.text_primary));
            });
        }
        action
    }

    fn draw_activities(
        &self,
        ui: &mut egui::Ui,
        activities: &[AgentUiActivity],
        tool_results: &HashMap<String, AgentUiToolResult>,
    ) -> Option<String> {
        let mut open_result_call_id = None;
        for activity in activities {
            let status = match activity.status {
                AgentUiActivityStatus::Running => "Running",
                AgentUiActivityStatus::AwaitingConfirmation => "Needs approval",
                AgentUiActivityStatus::Success => "Done",
                AgentUiActivityStatus::Failed => "Failed",
                AgentUiActivityStatus::Cancelled => "Cancelled",
            };
            let duration = activity
                .duration_ms
                .map(|duration| format!(" · {duration} ms"))
                .unwrap_or_default();
            ui.label(
                RichText::new(format!("{status} · {}{duration}", activity.label))
                    .small()
                    .color(self.theme.text_secondary),
            );
            if let Some(call_id) = &activity.call_id {
                if let Some(tool_result) = tool_results.get(call_id) {
                    if let db_pro_core::domain::agent::AgentToolOutput::QueryResult {
                        summary,
                        result_count,
                        statement_index,
                    } = &tool_result.output
                    {
                        let sample_len = summary.sample_rows.len();
                        let total_rows = summary.row_count.unwrap_or(sample_len as u64);
                        let is_sampled = total_rows > sample_len as u64;
                        let rows = if is_sampled {
                            format!("Showing {sample_len} sampled rows of {total_rows}")
                        } else {
                            format!("{total_rows} rows")
                        };
                        let columns = format!("{} cols", summary.columns.len());
                        let count = if *result_count > 1 {
                            if let Some(index) = statement_index {
                                format!(" (statement #{})", index + 1)
                            } else {
                                format!(" ({result_count} results)")
                            }
                        } else {
                            String::new()
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("↳ {rows}, {columns}{count}"))
                                    .small()
                                    .color(self.theme.text_muted),
                            );
                            let label = if is_sampled {
                                "Open sample in Results"
                            } else {
                                "Open in Results"
                            };
                            if Button::new(self.theme)
                                .icon(Icon::Table2)
                                .text(label)
                                .variant(ButtonVariant::Secondary)
                                .size(ButtonSize::Sm)
                                .show(ui)
                                .clicked()
                            {
                                open_result_call_id = Some(call_id.clone());
                            }
                        });
                    }
                }
            }
        }
        open_result_call_id
    }

    fn draw_confirmation(&self, ui: &mut egui::Ui, pending: &AgentUiConfirmation) -> Option<AgentThreadAction> {
        ui.add_space(SPACE_SM);
        if matches!(
            pending.kind,
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive
        ) {
            editor_frame(self.theme).show(ui, |ui| {
                ui.label(
                    RichText::new("Waiting for destructive-query approval")
                        .strong()
                        .color(self.theme.danger),
                );
                ui.label(
                    RichText::new("Review the exact target and SQL in the confirmation dialog.")
                        .small()
                        .color(self.theme.text_secondary),
                );
            });
            return None;
        }
        let mut action = None;
        editor_frame(self.theme).show(ui, |ui| {
            ui.label(
                RichText::new(confirmation_title(pending.kind))
                    .strong()
                    .color(self.theme.text_primary),
            );
            ui.label(
                RichText::new(format!("Target query: {}", pending.document_id))
                    .small()
                    .color(self.theme.accent),
            );
            if pending.document_id != self.document_id {
                ui.label(
                    RichText::new("This action targets a different query tab.")
                        .small()
                        .color(self.theme.warning),
                );
            }
            self.draw_confirmation_target(ui, pending);
            self.draw_patch_preview(ui, pending.preview.as_ref());
            self.draw_query_confirmation_preview(ui, pending);
            if pending.preview.is_none() {
                self.draw_confirmation_notice(ui, pending.kind);
            }
            action = self.draw_confirmation_actions(ui, pending.kind);
        });
        action
    }

    fn draw_confirmation_target(&self, ui: &mut egui::Ui, pending: &AgentUiConfirmation) {
        let connection = pending.connection_id.as_deref().unwrap_or("current connection");
        let schema = pending.schema.as_deref().unwrap_or("default schema");
        ui.label(
            RichText::new(format!(
                "Target database: {connection} · {schema} · document version {}",
                pending.document_version
            ))
            .small()
            .color(self.theme.text_secondary),
        );
    }

    fn draw_query_confirmation_preview(&self, ui: &mut egui::Ui, pending: &AgentUiConfirmation) {
        let is_query_confirmation = matches!(
            pending.kind,
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunReadOnly
                | db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunMutation
                | db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive
                | db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunUnknown
        );
        let Some(sql) = pending
            .sql
            .as_deref()
            .filter(|sql| is_query_confirmation && !sql.trim().is_empty())
        else {
            return;
        };
        ui.add_space(SPACE_XS);
        ui.label(
            RichText::new("Exact SQL to execute")
                .small()
                .strong()
                .color(self.theme.text_secondary),
        );
        ScrollArea::new(self.theme)
            .id_salt(("agent-confirmation-sql", pending.request_hash.clone()))
            .max_height(148.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.label(RichText::new(sql).monospace().color(self.theme.text_primary));
            });
    }

    fn draw_patch_preview(&self, ui: &mut egui::Ui, preview: Option<&db_pro_core::domain::agent::AgentToolOutput>) {
        let Some(db_pro_core::domain::agent::AgentToolOutput::PatchPreview { original, proposed, .. }) = preview else {
            return;
        };
        let diff = db_pro_ui::components::diff::build_unified_diff(
            original,
            proposed,
            db_pro_ui::components::diff::DiffOptions::default(),
        );
        crate::components::SplitDiffViewer::new("Proposed SQL change", &diff, self.theme)
            .with_language(db_pro_ui::components::ReviewLanguage::Sql)
            .show(ui);
    }

    fn draw_confirmation_notice(
        &self,
        ui: &mut egui::Ui,
        kind: db_pro_core::domain::agent_workflow::AgentConfirmationKind,
    ) {
        let (message, color) = match kind {
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunMutation => (
                "Warning: This mutation will modify database data or schema.",
                self.theme.warning,
            ),
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive => (
                "Caution: Destructive query may irreversibly drop or truncate data.",
                self.theme.danger,
            ),
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunUnknown => (
                "Classification unknown: Review the query carefully before running.",
                self.theme.text_secondary,
            ),
            _ => (
                "Review the requested action before continuing.",
                self.theme.text_secondary,
            ),
        };
        ui.label(RichText::new(message).small().color(color));
    }

    fn draw_confirmation_actions(
        &self,
        ui: &mut egui::Ui,
        kind: db_pro_core::domain::agent_workflow::AgentConfirmationKind,
    ) -> Option<AgentThreadAction> {
        let approve_label = match kind {
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::ApplyPatch => "Apply Change",
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunReadOnly => "Run Query",
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunMutation => "Run Mutation",
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive => "Execute Destructive Query",
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunUnknown => "Run Unclassified Query",
        };
        let approve_variant = if matches!(
            kind,
            db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive
        ) {
            ButtonVariant::Destructive
        } else {
            ButtonVariant::Default
        };
        let mut action = None;
        ui.horizontal(|ui| {
            if Button::new(self.theme)
                .icon(Icon::Check)
                .text(approve_label)
                .variant(approve_variant)
                .size(ButtonSize::Sm)
                .show(ui)
                .clicked()
            {
                action = Some(AgentThreadAction::Confirm(true));
            }
            if Button::new(self.theme)
                .icon(Icon::X)
                .text("Reject")
                .variant(ButtonVariant::Secondary)
                .size(ButtonSize::Sm)
                .show(ui)
                .clicked()
            {
                action = Some(AgentThreadAction::Confirm(false));
            }
        });
        action
    }

    fn draw_retry(&self, ui: &mut egui::Ui) -> bool {
        ui.add_space(SPACE_SM);
        ui.horizontal(|ui| {
            Button::new(self.theme)
                .icon(Icon::RotateCcw)
                .text("Retry")
                .variant(ButtonVariant::Secondary)
                .size(ButtonSize::Sm)
                .show(ui)
                .clicked()
        })
        .inner
    }

    fn draw_waiting_for_approval(&self, ui: &mut egui::Ui) {
        ui.add_space(SPACE_SM);
        editor_frame(self.theme).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(char::from(Icon::LoaderCircle).to_string())
                        .font(font_icon(ICON_XS))
                        .color(self.theme.accent),
                );
                ui.label(
                    RichText::new("Waiting for your approval…")
                        .small()
                        .strong()
                        .color(self.theme.accent),
                );
            });
        });
    }

    fn draw_thinking(&self, ui: &mut egui::Ui) {
        ui.add_space(SPACE_SM);
        AgentThinking::new("Working in this query…", &mut true, self.theme)
            .is_active(true)
            .show(ui);
    }
}

pub(super) fn confirmation_title(kind: db_pro_core::domain::agent_workflow::AgentConfirmationKind) -> &'static str {
    match kind {
        db_pro_core::domain::agent_workflow::AgentConfirmationKind::ApplyPatch => "Apply Agent change?",
        db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunReadOnly => "Run read-only query?",
        db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunMutation => "Run mutation?",
        db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunDestructive => "Execute destructive query?",
        db_pro_core::domain::agent_workflow::AgentConfirmationKind::RunUnknown => "Run unclassified query?",
    }
}

#[cfg(test)]
#[path = "tests/agent_thread_surface_view_tests.rs"]
mod tests;
