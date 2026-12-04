use super::QueryWorkbench;
use db_pro_protocol::{UiCommand, UiEvent, UiSavedQuerySummary};
use gpui_kit::{App, Context, Window};

mod folders;
mod mutations;
mod query_rows;
mod view;

impl QueryWorkbench {
    pub(super) fn on_saved_query_event(&mut self, event: &UiEvent) -> bool {
        if self.on_query_folder_event(event) {
            return true;
        }
        match event {
            UiEvent::SavedQueriesLoaded { request_id, queries } => self.apply_saved_queries(request_id, queries),
            UiEvent::QuerySaved { request_id, .. } => self.apply_query_saved(request_id),
            UiEvent::OperationCompleted { request_id, operation } => {
                self.apply_saved_query_operation(request_id, operation)
            }
            UiEvent::QueryFailed { request_id, message } => self.apply_saved_query_failure(request_id, message),
            _ => false,
        }
    }

    fn apply_saved_queries(
        &mut self,
        request_id: &db_pro_protocol::RequestId,
        queries: &[UiSavedQuerySummary],
    ) -> bool {
        if self.saved_queries_request != Some(*request_id) {
            return false;
        }
        self.saved_queries_request = None;
        self.saved_queries = Some(queries.to_vec());
        self.saved_queries_error = None;
        true
    }

    fn apply_query_saved(&mut self, request_id: &db_pro_protocol::RequestId) -> bool {
        if self.move_saved_query_request == Some(*request_id) {
            self.move_saved_query_request = None;
            self.moving_saved_query = None;
            self.saved_queries_error = None;
            self.active_tab_mut().status = "Moved saved query".to_owned();
        } else if self.save_query_request == Some(*request_id) {
            self.save_query_request = None;
            if let Some((tab_id, sql)) = self.saving_query_snapshot.take() {
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
                    tab.set_clean_sql(sql);
                    tab.status = "Saved query".to_owned();
                }
            }
            self.saved_queries_error = None;
        } else {
            return false;
        }
        self.reload_saved_queries();
        true
    }

    fn apply_saved_query_operation(&mut self, request_id: &db_pro_protocol::RequestId, operation: &str) -> bool {
        if self.rename_saved_query_request == Some(*request_id) && operation == "query.renamed" {
            self.rename_saved_query_request = None;
            self.rename_saved_query_id = None;
            self.saved_queries_error = None;
            self.active_tab_mut().status = "Renamed saved query".to_owned();
            self.reload_saved_queries();
            return true;
        }
        if self.delete_saved_query_request == Some(*request_id) && operation == "query.deleted" {
            self.delete_saved_query_request = None;
            self.delete_saved_query_confirmation = None;
            self.saved_queries_error = None;
            self.active_tab_mut().status = "Deleted saved query".to_owned();
            self.reload_saved_queries();
            return true;
        }
        false
    }

    fn apply_saved_query_failure(&mut self, request_id: &db_pro_protocol::RequestId, message: &str) -> bool {
        if self.saved_queries_request == Some(*request_id) {
            self.saved_queries_request = None;
        } else if self.save_query_request == Some(*request_id) {
            self.save_query_request = None;
            self.saving_query_snapshot = None;
        } else if self.move_saved_query_request == Some(*request_id) {
            self.move_saved_query_request = None;
        } else if self.rename_saved_query_request == Some(*request_id) {
            self.rename_saved_query_request = None;
        } else if self.delete_saved_query_request == Some(*request_id) {
            self.delete_saved_query_request = None;
        } else {
            return false;
        }
        self.saved_queries_error = Some(message.to_owned());
        true
    }

    pub(super) fn reload_saved_queries(&mut self) {
        let request_id = self.bridge.next_request_id();
        self.saved_queries_request = Some(request_id);
        self.saved_queries_error = None;
        if self
            .bridge
            .send(UiCommand::ListSavedQueries {
                request_id,
                connection_id: self.connection.id.clone(),
            })
            .is_err()
        {
            self.saved_queries_request = None;
            self.saved_queries_error = Some("Runtime command channel is closed".to_owned());
        }
    }

    fn open_saved_query(&mut self, query: &UiSavedQuerySummary, window: &mut Window, cx: &mut Context<Self>) {
        self.active_tab_mut().replace_sql(&query.sql, window, cx);
        self.clear_output();
        let tab = self.active_tab_mut();
        tab.error = None;
        tab.destructive_confirmation = None;
        tab.status = format!("Loaded {}", query.name);
    }

    pub(crate) fn save_query(&mut self, cx: &App) {
        if self.save_query_request.is_some() {
            return;
        }
        let Some((name, sql)) = self.saved_query_to_save(cx) else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        let saving_snapshot = (self.active_tab().id.clone(), sql.clone());
        match self.bridge.send(UiCommand::SaveQuery {
            request_id,
            connection_id: self.connection.id.clone(),
            saved_query_id: None,
            name,
            sql,
            folder: self.selected_saved_query_folder.clone(),
        }) {
            Ok(()) => {
                self.save_query_request = Some(request_id);
                self.saving_query_snapshot = Some(saving_snapshot);
                self.saved_queries_error = None;
                self.active_tab_mut().status = "Saving query…".to_owned();
            }
            Err(_) => self.saved_queries_error = Some("Runtime command channel is closed".to_owned()),
        }
    }

    fn saved_query_to_save(&mut self, cx: &App) -> Option<(String, String)> {
        let name = self.saved_query_name.read(cx).value().trim().to_owned();
        let sql = self.active_tab().editor.read(cx).value().to_string();
        if name.is_empty() {
            self.saved_queries_error = Some("Enter a name before saving this query.".to_owned());
        } else if sql.trim().is_empty() {
            self.saved_queries_error = Some("Enter SQL before saving this query.".to_owned());
        } else {
            return Some((name, sql));
        }
        None
    }
}
