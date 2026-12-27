use super::QueryWorkbench;
use gpui_kit::App;

impl QueryWorkbench {
    /// A statement, export or schema change is using the session right now.
    pub(crate) fn has_session_work(&self) -> bool {
        self.tabs.iter().any(|tab| tab.running_request.is_some())
            || self.export_run.is_some()
            || self.sidebar.destroy_run.is_some()
            || self.is_table_design_running()
    }

    pub(crate) fn connection_close_blocker(&self) -> Option<&'static str> {
        if self.tabs.iter().any(|tab| tab.running_request.is_some()) {
            return Some("Wait for running queries to finish before closing this connection.");
        }
        if self.session_lost_label().is_some() && !self.is_idle_disconnected() {
            return Some("Reconnect and verify the interrupted write before closing this connection.");
        }
        if self.tabs.iter().any(|tab| tab.tx_ledger.has_failed()) {
            return Some("Roll back the failed transaction before closing this connection.");
        }
        if self
            .tabs
            .iter()
            .any(|tab| tab.in_transaction || tab.pending_transaction.is_some())
        {
            return Some("Commit or roll back open transactions before closing this connection.");
        }
        if self.tabs.iter().any(|tab| tab.destructive_confirmation.is_some()) {
            return Some("Resolve the pending query confirmation before closing this connection.");
        }
        if self.export_run.is_some() {
            return Some("Wait for the running export to finish, or stop it, before closing this connection.");
        }
        if self.sidebar.destroy_run.is_some() || self.is_table_design_running() {
            return Some("Wait for the running schema change to finish before closing this connection.");
        }
        if self.schema_diagram_layout_save_request.is_some() {
            return Some("Wait for the schema layout save to finish before closing this connection.");
        }
        if self.schema_diagram_focus.is_some() && self.schema_diagram_layout_load_request.is_some() {
            return Some("Wait for the schema layout to load before closing this connection.");
        }
        if self.tabs.iter().any(|tab| tab.query_schema.request_id.is_some()) {
            return Some("Wait for schema loading to finish before closing this connection.");
        }
        if self.all_table_previews().any(|preview| {
            preview.request_id.is_some()
                || preview.table_info_request.is_some()
                || preview.edit.is_pending()
                || preview.edit.outcome_unknown
        }) {
            return Some("Wait for table preview or edits to finish before closing this connection.");
        }
        None
    }

    pub(crate) fn has_unsaved_workspace_changes(&self, cx: &App) -> bool {
        self.tabs.iter().any(|tab| tab.is_dirty(cx))
            || self.all_table_previews().any(super::table_tabs::has_unsaved_edits)
    }
}
