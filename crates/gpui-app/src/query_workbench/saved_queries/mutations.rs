use super::QueryWorkbench;
use db_pro_protocol::{UiCommand, UiSavedQuerySummary};
use gpui_kit::{App, Context, Window};

impl QueryWorkbench {
    pub(super) fn begin_rename_saved_query(
        &mut self,
        query: &UiSavedQuerySummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.rename_query_name
            .update(cx, |input, cx| input.set_value(&query.name, window, cx));
        self.rename_saved_query_id = Some(query.id.clone());
        self.delete_saved_query_confirmation = None;
        self.saved_queries_error = None;
    }

    pub(super) fn cancel_rename_saved_query(&mut self) {
        self.rename_saved_query_id = None;
        self.saved_queries_error = None;
    }

    pub(super) fn rename_saved_query(&mut self, cx: &App) {
        if self.rename_saved_query_request.is_some() {
            return;
        }
        let Some(id) = self.rename_saved_query_id.clone() else {
            return;
        };
        let name = self.rename_query_name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.saved_queries_error = Some("Enter a name for this saved query.".to_owned());
            return;
        }
        let request_id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::RenameSavedQuery { request_id, id, name }) {
            Ok(()) => {
                self.rename_saved_query_request = Some(request_id);
                self.saved_queries_error = None;
            }
            Err(_) => self.saved_queries_error = Some("Runtime command channel is closed".to_owned()),
        }
    }

    pub(super) fn request_delete_saved_query(&mut self, query: &UiSavedQuerySummary) {
        self.delete_saved_query_confirmation = Some(query.clone());
        self.rename_saved_query_id = None;
        self.saved_queries_error = None;
    }

    pub(super) fn delete_saved_query(&mut self) {
        if self.delete_saved_query_request.is_some() {
            return;
        }
        let Some(query) = &self.delete_saved_query_confirmation else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::DeleteSavedQuery {
            request_id,
            id: query.id.clone(),
        }) {
            Ok(()) => {
                self.delete_saved_query_request = Some(request_id);
                self.saved_queries_error = None;
            }
            Err(_) => self.saved_queries_error = Some("Runtime command channel is closed".to_owned()),
        }
    }

    pub(super) fn begin_move_saved_query(&mut self, query: &UiSavedQuerySummary) {
        self.moving_saved_query = Some(query.clone());
        self.rename_saved_query_id = None;
        self.delete_saved_query_confirmation = None;
        self.saved_queries_error = None;
    }

    pub(super) fn cancel_move_saved_query(&mut self) {
        if self.move_saved_query_request.is_none() {
            self.moving_saved_query = None;
            self.saved_queries_error = None;
        }
    }

    pub(super) fn move_saved_query(&mut self, folder: Option<String>) {
        if self.move_saved_query_request.is_some() {
            return;
        }
        let Some(query) = &self.moving_saved_query else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::SaveQuery {
            request_id,
            connection_id: self.connection.id.clone(),
            saved_query_id: Some(query.id.clone()),
            name: query.name.clone(),
            sql: query.sql.clone(),
            folder,
        }) {
            Ok(()) => {
                self.move_saved_query_request = Some(request_id);
                self.saved_queries_error = None;
            }
            Err(_) => self.saved_queries_error = Some("Runtime command channel is closed".to_owned()),
        }
    }
}
