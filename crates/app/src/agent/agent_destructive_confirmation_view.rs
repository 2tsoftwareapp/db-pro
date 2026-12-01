//! Centered destructive-query approval surface for Agent runs.
//!
//! The chat thread keeps a compact waiting marker; destructive execution itself is
//! reviewed in a modal because the narrow Agent rail is not an appropriate place
//! to inspect target identity and exact SQL.

use super::*;
use crate::components::button::{Button, ButtonSize, ButtonVariant};
use db_pro_core::domain::agent_workflow::AgentConfirmationKind;

use super::agent_workflow_state::AgentUiConfirmation;

struct AgentDestructiveConfirmationView {
    session_document_id: String,
    pending: AgentUiConfirmation,
    target_index: Option<usize>,
    target_title: String,
    target_active: bool,
    connection_name: String,
    connection_detail: String,
    schema: String,
    sql: String,
    statements: Vec<String>,
    acknowledged: bool,
    confirm: bool,
    reject: bool,
    open_target: bool,
}

impl AgentDestructiveConfirmationView {
    fn gather(app: &DbProApp) -> Option<Self> {
        let sessions = destructive_sessions(app);
        let active_document_id = app
            .query
            .session
            .documents
            .get(app.query.session.active_document_index)
            .map(|document| document.id.as_str());
        let session_index = selected_session_index(&sessions, active_document_id);
        let (session_document_id, pending) = sessions.get(session_index)?.clone();
        let (target_index, target_title, target_active) = target_context(app, &pending);
        let connection = pending
            .connection_id
            .as_deref()
            .and_then(|connection_id| app.connection.catalog.find(connection_id));
        let connection_name = connection_display_name(connection, pending.connection_id.as_deref());
        let sql = pending.sql.clone().unwrap_or_default();
        let acknowledged = app
            .agent
            .sessions
            .get(&session_document_id)
            .map(|session| session.destructive_confirmation_acknowledged)
            .unwrap_or(false);

        Some(Self {
            session_document_id,
            target_active,
            target_index,
            target_title,
            connection_name,
            connection_detail: connection_detail(connection),
            schema: pending.schema.clone().unwrap_or_else(|| "default schema".to_owned()),
            statements: db_pro_core::domain::safety::split_statements(&sql),
            sql,
            pending,
            acknowledged,
            confirm: false,
            reject: false,
            open_target: false,
        })
    }

    fn draw(&mut self, ctx: &egui::Context, theme: DbProTheme) -> bool {
        let mut open = true;
        let focus_key = egui::Id::new((
            "agent-destructive-cancel-focus",
            self.pending.call_id.clone(),
            self.pending.request_hash.clone(),
        ));
        let access_label = format!(
            "Execute destructive query dialog. Target query {} on {}. {} destructive statement{} in this script. Review the exact SQL. This action cannot be undone.",
            self.target_title,
            self.connection_name,
            self.statements.len(),
            if self.statements.len() == 1 { "" } else { "s" }
        );
        Dialog::new(&mut open, "Execute destructive query?", theme)
            .description("The agent is waiting for your approval. Review the exact target and SQL before continuing.")
            .access_label(access_label)
            .id_salt(("agent-destructive-confirmation", self.pending.request_hash.clone()))
            .width(680.0)
            .show_framed_ctx(ctx, |frame| {
                frame.body(|ui| self.draw_body(ui, theme));
                frame.footer(|ui| self.draw_footer(ui, theme, focus_key));
            });
        open
    }

    fn draw_body(&mut self, ui: &mut egui::Ui, theme: DbProTheme) {
        self.draw_target_section(ui, theme);
        ui.add_space(SPACE_SM);
        self.draw_statement_overview(ui, theme);
        ui.add_space(SPACE_SM);
        self.draw_sql_preview(ui, theme);
        ui.add_space(SPACE_SM);
        ui.label(
            RichText::new("This action may irreversibly drop or truncate database objects.")
                .strong()
                .color(theme.danger),
        );
        ui.add_space(SPACE_XS);
        Checkbox::new(
            &mut self.acknowledged,
            "I understand this action cannot be undone",
            theme,
        )
        .show(ui);
        ui.add_space(SPACE_XS);
        ui.label(
            RichText::new("Keyboard: Esc cancels · Tab moves focus · Space or Enter activates the focused control.")
                .small()
                .color(theme.text_muted),
        );
    }

    fn draw_target_section(&mut self, ui: &mut egui::Ui, theme: DbProTheme) {
        draw_target_row(ui, theme, "Query", &self.target_title);
        draw_target_row(ui, theme, "Connection", &self.connection_name);
        draw_target_row(
            ui,
            theme,
            "Target",
            &format!("{} · schema {}", self.connection_detail, self.schema),
        );
        draw_target_row(ui, theme, "Query version", &self.pending.document_version.to_string());
        if self.target_active {
            return;
        }
        ui.add_space(SPACE_XS);
        ui.label(
            RichText::new("This action targets a different query tab. Open it before executing.")
                .small()
                .strong()
                .color(theme.warning),
        );
        if self.target_index.is_some()
            && Button::new(theme)
                .icon(Icon::SquareArrowOutUpRight)
                .text("Open target query")
                .variant(ButtonVariant::Secondary)
                .size(ButtonSize::Sm)
                .show(ui)
                .clicked()
        {
            self.open_target = true;
        }
    }

    fn draw_statement_overview(&self, ui: &mut egui::Ui, theme: DbProTheme) {
        let statement_count = self.statements.len();
        ui.label(
            RichText::new(format!(
                "{} statement{} in this script",
                statement_count,
                if statement_count == 1 { "" } else { "s" }
            ))
            .small()
            .strong()
            .color(theme.text_secondary),
        );
        if self.statements.is_empty() {
            return;
        }
        Card::new(theme).fill_width().show(ui, |ui| {
            for (index, statement) in self.statements.iter().take(3).enumerate() {
                ui.label(
                    RichText::new(format!("{}. {}", index + 1, statement_overview(statement)))
                        .small()
                        .monospace()
                        .color(theme.text_primary),
                );
            }
            if statement_count > 3 {
                ui.label(
                    RichText::new(format!("… {} more statements", statement_count - 3))
                        .small()
                        .color(theme.text_secondary),
                );
            }
        });
    }

    fn draw_sql_preview(&self, ui: &mut egui::Ui, theme: DbProTheme) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Exact SQL to execute")
                    .small()
                    .strong()
                    .color(theme.text_secondary),
            );
            if Button::new(theme)
                .icon(Icon::Copy)
                .text("Copy SQL")
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .show(ui)
                .clicked()
            {
                ui.ctx().copy_text(self.sql.clone());
            }
        });
        Card::new(theme).fill_width().show(ui, |ui| {
            ScrollArea::new(theme)
                .id_salt(("agent-destructive-modal-sql", self.pending.request_hash.clone()))
                .max_height(220.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.label(RichText::new(&self.sql).monospace().color(theme.text_primary));
                });
        });
    }

    fn draw_footer(&mut self, ui: &mut egui::Ui, theme: DbProTheme, focus_key: egui::Id) {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if Button::new(theme)
                .icon(Icon::Check)
                .text("Execute Destructive Query")
                .variant(ButtonVariant::Destructive)
                .size(ButtonSize::Sm)
                .enabled(destructive_execute_enabled(self.acknowledged, self.target_active))
                .show(ui)
                .clicked()
            {
                self.confirm = true;
            }
            ui.add_space(SPACE_SM);
            let cancel_response = Button::new(theme)
                .icon(Icon::X)
                .text("Cancel")
                .variant(ButtonVariant::Secondary)
                .size(ButtonSize::Sm)
                .show(ui);
            let focus_written = ui.data_mut(|data| data.get_persisted::<bool>(focus_key).unwrap_or(false));
            if !focus_written {
                cancel_response.request_focus();
                ui.data_mut(|data| data.insert_persisted(focus_key, true));
            }
            if cancel_response.clicked() {
                self.reject = true;
            }
        });
    }
}

impl DbProApp {
    pub(super) fn draw_agent_destructive_confirmation_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut view) = AgentDestructiveConfirmationView::gather(self) else {
            return;
        };
        let open = view.draw(ctx, self.theme);

        if let Some(session) = self.agent.sessions.get_mut(&view.session_document_id) {
            session.destructive_confirmation_acknowledged = view.acknowledged;
        }
        if view.open_target {
            if let Some(index) = view.target_index {
                self.query.session.select_document(index);
                self.workspace.active_tab = WorkspaceTab::Query;
                self.workspace.activity = Activity::Queries;
            }
        }
        if view.confirm {
            queue_focus_after_resolution(self, ctx, true);
            self.agent_confirmation_action_for_document(&view.session_document_id, true);
        } else if view.reject || !open {
            queue_focus_after_resolution(self, ctx, false);
            self.agent_confirmation_action_for_document(&view.session_document_id, false);
        }
    }
}

fn queue_focus_after_resolution(app: &mut DbProApp, ctx: &egui::Context, approved: bool) {
    if approved {
        app.query.editor.query_focus_editor_on_open = true;
    } else {
        ctx.memory_mut(|memory| memory.request_focus(egui::Id::new("agent-composer-prompt")));
    }
}

fn destructive_sessions(app: &DbProApp) -> Vec<(String, AgentUiConfirmation)> {
    let mut sessions = app
        .agent
        .sessions
        .iter()
        .filter_map(|(document_id, session)| {
            session
                .pending_confirmation
                .as_ref()
                .filter(|pending| pending.kind == AgentConfirmationKind::RunDestructive)
                .map(|pending| (document_id.clone(), pending.clone()))
        })
        .collect::<Vec<_>>();
    sessions.sort_by(|(left, _), (right, _)| left.cmp(right));
    sessions
}

fn selected_session_index(sessions: &[(String, AgentUiConfirmation)], active_document_id: Option<&str>) -> usize {
    active_document_id
        .and_then(|active| sessions.iter().position(|(document_id, _)| document_id == active))
        .unwrap_or(0)
}

fn target_context(app: &DbProApp, pending: &AgentUiConfirmation) -> (Option<usize>, String, bool) {
    let target_index = app
        .query
        .session
        .documents
        .iter()
        .position(|document| document.id == pending.document_id);
    let target_title = target_index
        .and_then(|index| app.query.session.documents.get(index))
        .map(|document| document.title.clone())
        .unwrap_or_else(|| pending.document_id.clone());
    let target_active = target_index == Some(app.query.session.active_document_index);
    (target_index, target_title, target_active)
}

fn connection_display_name(connection: Option<&UiConnectionSummary>, fallback_id: Option<&str>) -> String {
    connection
        .map(|connection| connection.name.clone())
        .or_else(|| fallback_id.map(str::to_owned))
        .unwrap_or_else(|| "Current connection".to_owned())
}

fn connection_detail(connection: Option<&UiConnectionSummary>) -> String {
    let Some(connection) = connection else {
        return "Connection details unavailable".to_owned();
    };
    if connection.driver.eq_ignore_ascii_case("sqlite") {
        format!(
            "{} · {} · {}",
            connection.environment.as_label(),
            connection.driver,
            connection.host
        )
    } else {
        format!(
            "{} · {} · {}:{} · {}",
            connection.environment.as_label(),
            connection.driver,
            connection.host,
            connection.port,
            connection.database
        )
    }
}

fn statement_overview(statement: &str) -> String {
    let collapsed = collapse_statement(statement);
    if let Some(overview) = drop_statement_overview(&collapsed) {
        return overview;
    }
    if let Some(overview) = truncate_statement_overview(&collapsed) {
        return overview;
    }
    truncate_overview(collapsed)
}

fn collapse_statement(statement: &str) -> String {
    statement
        .lines()
        .skip_while(|line| line.trim_start().is_empty() || line.trim_start().starts_with("--"))
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn drop_statement_overview(collapsed: &str) -> Option<String> {
    let tokens = collapsed.split_whitespace().collect::<Vec<_>>();
    if !tokens.first().is_some_and(|token| token.eq_ignore_ascii_case("drop")) {
        return None;
    }
    let kind = tokens.get(1).copied().unwrap_or("object").to_uppercase();
    let object_index = if tokens.get(2).is_some_and(|token| token.eq_ignore_ascii_case("if"))
        && tokens.get(3).is_some_and(|token| token.eq_ignore_ascii_case("exists"))
    {
        4
    } else {
        2
    };
    let object = tokens.get(object_index)?.trim_end_matches(';');
    let cascade = tokens
        .iter()
        .any(|token| token.trim_end_matches(';').eq_ignore_ascii_case("cascade"));
    Some(format!("DROP {kind} {object}{}", if cascade { " CASCADE" } else { "" }))
}

fn truncate_statement_overview(collapsed: &str) -> Option<String> {
    let tokens = collapsed.split_whitespace().collect::<Vec<_>>();
    if !tokens
        .first()
        .is_some_and(|token| token.eq_ignore_ascii_case("truncate"))
    {
        return None;
    }
    let object_index = if tokens.get(1).is_some_and(|token| token.eq_ignore_ascii_case("table")) {
        2
    } else {
        1
    };
    tokens
        .get(object_index)
        .map(|object| format!("TRUNCATE TABLE {}", object.trim_end_matches(';')))
}

fn truncate_overview(collapsed: String) -> String {
    const MAX_CHARS: usize = 140;
    if collapsed.chars().count() <= MAX_CHARS {
        collapsed
    } else {
        let mut shortened = collapsed.chars().take(MAX_CHARS - 1).collect::<String>();
        shortened.push('…');
        shortened
    }
}

fn destructive_execute_enabled(acknowledged: bool, target_active: bool) -> bool {
    acknowledged && target_active
}

fn draw_target_row(ui: &mut egui::Ui, theme: DbProTheme, label: &str, value: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{label}:"))
                .small()
                .strong()
                .color(theme.text_secondary),
        );
        ui.label(RichText::new(value).small().color(theme.text_primary));
    });
}

#[cfg(test)]
#[path = "tests/agent_destructive_confirmation_view_tests.rs"]
mod tests;
