//! Interaction boundary for a connection row in the database explorer.
//!
//! This module owns row painting and user intent collection. The application
//! root owns the reducer that turns those intents into connection, workspace,
//! and overlay state changes.

use super::explorer_tree::{draw_codex_tree_row, CodexTreeRow};
use super::{context_action_menu, ctx_menu_item, is_context_menu_triggered, DbProTheme, UiConnectionSummary};
use crate::components::Separator;
use eframe::egui;
use lucide_icons::Icon;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConnectionRowAction {
    Connect,
    Disconnect,
    Reconnect,
    RefreshSchema,
    NewScript,
    OpenErDiagram,
    AskAgent,
    CreateTable,
    CopyName,
    CopyConnectionString,
    Edit,
    Duplicate,
    Delete,
}

pub(crate) struct ConnectionRowRender {
    pub(crate) is_open: bool,
    pub(crate) actions: Vec<ConnectionRowAction>,
}

pub(crate) struct ConnectionRowContext<'a> {
    pub(crate) theme: DbProTheme,
    pub(crate) connection: &'a UiConnectionSummary,
    pub(crate) is_connected: bool,
    pub(crate) is_active: bool,
    pub(crate) is_connecting: bool,
    pub(crate) is_failed: bool,
    pub(crate) modifier: &'static str,
}

impl ConnectionRowContext<'_> {
    pub(crate) fn draw(&self, ui: &mut egui::Ui) -> ConnectionRowRender {
        let connection = self.connection;
        let id = ui.make_persistent_id(("codex_conn_node", &connection.id));
        let mut collapsing = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            self.is_connected || self.is_connecting || self.is_failed,
        );
        let is_open = collapsing.is_open();
        let (response, chevron_clicked) = self.draw_row(ui, is_open);
        let is_context_menu = is_context_menu_triggered(&response, ui);
        let mut actions = connection_context_menu(ui, &response, self.is_connected, self.theme, self.modifier);
        self.apply_row_interaction(
            ui,
            &mut collapsing,
            is_open,
            chevron_clicked,
            response.clicked() && !is_context_menu,
            &mut actions,
        );

        ConnectionRowRender {
            is_open: collapsing.is_open(),
            actions,
        }
    }

    fn draw_row(&self, ui: &mut egui::Ui, is_open: bool) -> (egui::Response, bool) {
        draw_codex_tree_row(
            ui,
            &self.theme,
            CodexTreeRow {
                depth: 0,
                is_expandable: true,
                is_expanded: is_open,
                icon: Icon::Database,
                icon_color: self.icon_color(),
                label: &self.connection.name,
                is_selected: self.is_connected,
                is_dimmed: !self.is_connected && !self.is_failed && !self.is_connecting,
                status_dot: Some(self.status_dot()),
                badge_text: Some(self.badge_text()),
                badge_accent: self.is_connected || self.is_failed,
                count_text: None,
                detail_text: None,
            },
        )
    }

    fn apply_row_interaction(
        &self,
        ui: &egui::Ui,
        collapsing: &mut egui::collapsing_header::CollapsingState,
        is_open: bool,
        chevron_clicked: bool,
        clicked: bool,
        actions: &mut Vec<ConnectionRowAction>,
    ) {
        if chevron_clicked {
            collapsing.set_open(!is_open);
            collapsing.store(ui.ctx());
        } else if clicked {
            if self.is_connected && self.is_active {
                collapsing.set_open(!is_open);
            } else {
                // Not the focused connection (possibly live behind a bound tab):
                // clicking makes it the active connection, even while its session lives.
                if !self.is_connecting {
                    actions.push(ConnectionRowAction::Connect);
                }
                collapsing.set_open(true);
            }
            collapsing.store(ui.ctx());
        }
    }

    fn status_dot(&self) -> egui::Color32 {
        if self.is_connected {
            self.theme.success
        } else if self.is_connecting {
            self.theme.accent
        } else if self.is_failed {
            self.theme.danger
        } else {
            self.theme.text_muted
        }
    }

    fn icon_color(&self) -> egui::Color32 {
        if self.is_connected {
            self.theme.accent
        } else if self.is_failed {
            self.theme.danger
        } else {
            self.theme.text_muted
        }
    }

    fn badge_text(&self) -> &str {
        if self.is_failed {
            "ERR"
        } else {
            db_pro_core::domain::connection::DriverType::from_name(&self.connection.driver)
                .map_or(&self.connection.driver, |driver| driver.short_name())
        }
    }
}

#[cfg(test)]
#[path = "tests/explorer_connection_row_view_tests.rs"]
mod tests;

/// Rows are grouped by intent: open work on the database, manage the live session, then
/// manage the saved connection. Labels stay short because the menu is sized for the sidebar.
fn connection_context_menu(
    ui: &mut egui::Ui,
    response: &egui::Response,
    is_connected: bool,
    theme: DbProTheme,
    modifier: &str,
) -> Vec<ConnectionRowAction> {
    use ConnectionRowAction as Action;

    let mut actions = Vec::new();
    let new_query_shortcut = format!("{modifier}T");
    let text = theme.text_primary;
    context_action_menu(ui, response, theme, |ui, close_menu| {
        let mut item = |ui: &mut egui::Ui, icon: Icon, label: &str, shortcut: Option<&str>, color, action| {
            if ctx_menu_item(ui, Some(icon), label, shortcut, color, theme).clicked() {
                actions.push(action);
                *close_menu = true;
            }
        };

        item(ui, Icon::FileCode2, "New Query", Some(&new_query_shortcut), text, Action::NewScript);
        // Opens an editable CREATE TABLE sample; it never runs DDL by itself.
        item(ui, Icon::Plus, "Table Template", None, text, Action::CreateTable);
        item(ui, Icon::Workflow, "ER Diagram", None, text, Action::OpenErDiagram);
        item(ui, Icon::Bot, "Ask AI", None, text, Action::AskAgent);

        Separator::horizontal(theme).show(ui);
        if is_connected {
            item(ui, Icon::RotateCcw, "Refresh", Some("F5"), text, Action::RefreshSchema);
            item(ui, Icon::RefreshCw, "Reconnect", None, text, Action::Reconnect);
            item(ui, Icon::Unplug, "Disconnect", None, text, Action::Disconnect);
        } else {
            item(ui, Icon::Plug, "Connect", None, text, Action::Connect);
        }

        Separator::horizontal(theme).show(ui);
        item(ui, Icon::Pencil, "Edit…", Some("F4"), text, Action::Edit);
        item(ui, Icon::CopyPlus, "Duplicate", None, text, Action::Duplicate);
        item(ui, Icon::Copy, "Copy Name", None, text, Action::CopyName);
        item(ui, Icon::Link, "Copy URI", None, text, Action::CopyConnectionString);
        item(ui, Icon::Trash2, "Delete", Some("Del"), theme.danger, Action::Delete);
    });
    actions
}
