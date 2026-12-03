use super::QueryWorkbench;
use db_pro_protocol::{RequestId, UiCommand, UiEvent, UiQueryFolderSummary};
use gpui_kit::{App, Context, Window};

mod view;

impl QueryWorkbench {
    pub(super) fn on_query_folder_event(&mut self, event: &UiEvent) -> bool {
        match event {
            UiEvent::QueryFoldersLoaded { request_id, folders } => self.apply_query_folders(request_id, folders),
            UiEvent::OperationCompleted { request_id, operation }
                if self.create_query_folder_request == Some(*request_id) && operation == "query-folder.created" =>
            {
                self.create_query_folder_request = None;
                self.create_query_folder_visible = false;
                self.selected_saved_query_folder = self.pending_query_folder_name.take();
                self.saved_queries_error = None;
                self.active_tab_mut().status = "Created query folder".to_owned();
                self.reload_query_folders();
                true
            }
            UiEvent::OperationCompleted { request_id, operation }
                if self.delete_query_folder_request == Some(*request_id) && operation == "query-folder.deleted" =>
            {
                self.delete_query_folder_request = None;
                self.delete_query_folder_confirmation = None;
                self.saved_queries_error = None;
                self.active_tab_mut().status = "Deleted empty query folder".to_owned();
                self.reload_query_folders();
                true
            }
            UiEvent::QueryFailed { request_id, message } if self.apply_query_folder_failure(request_id, message) => {
                true
            }
            _ => false,
        }
    }

    fn apply_query_folders(&mut self, request_id: &RequestId, folders: &[UiQueryFolderSummary]) -> bool {
        if self.query_folders_request != Some(*request_id) {
            return false;
        }
        self.query_folders_request = None;
        self.query_folders = Some(folders.to_vec());
        if self
            .selected_saved_query_folder
            .as_ref()
            .is_some_and(|selected| !folders.iter().any(|folder| folder.name == *selected))
        {
            self.selected_saved_query_folder = None;
        }
        self.saved_queries_error = None;
        true
    }

    fn apply_query_folder_failure(&mut self, request_id: &RequestId, message: &str) -> bool {
        if self.query_folders_request == Some(*request_id) {
            self.query_folders_request = None;
        } else if self.create_query_folder_request == Some(*request_id) {
            self.create_query_folder_request = None;
            self.pending_query_folder_name = None;
        } else if self.delete_query_folder_request == Some(*request_id) {
            self.delete_query_folder_request = None;
        } else {
            return false;
        }
        self.saved_queries_error = Some(message.to_owned());
        true
    }

    pub(in crate::query_workbench) fn reload_query_folders(&mut self) {
        let request_id = self.bridge.next_request_id();
        self.query_folders_request = Some(request_id);
        if self
            .bridge
            .send(UiCommand::ListQueryFolders {
                request_id,
                connection_id: self.connection.id.clone(),
            })
            .is_err()
        {
            self.query_folders_request = None;
            self.saved_queries_error = Some("Runtime command channel is closed".to_owned());
        }
    }

    pub(super) fn show_create_query_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_query_folder_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.create_query_folder_visible = true;
        self.saved_queries_error = None;
    }

    pub(super) fn cancel_create_query_folder(&mut self) {
        self.create_query_folder_visible = false;
        self.saved_queries_error = None;
    }

    pub(super) fn create_query_folder(&mut self, cx: &App) {
        if self.create_query_folder_request.is_some() {
            return;
        }
        let name = self.new_query_folder_name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.saved_queries_error = Some("Enter a name for this folder.".to_owned());
            return;
        }
        let duplicate = self
            .query_folders
            .as_ref()
            .is_some_and(|folders| folders.iter().any(|folder| folder.name.eq_ignore_ascii_case(&name)));
        if duplicate {
            self.saved_queries_error = Some("A folder with this name already exists.".to_owned());
            return;
        }

        let request_id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::CreateQueryFolder {
            request_id,
            connection_id: self.connection.id.clone(),
            name: name.clone(),
        }) {
            Ok(()) => {
                self.create_query_folder_request = Some(request_id);
                self.pending_query_folder_name = Some(name);
                self.saved_queries_error = None;
                self.active_tab_mut().status = "Creating query folder…".to_owned();
            }
            Err(_) => self.saved_queries_error = Some("Runtime command channel is closed".to_owned()),
        }
    }

    pub(super) fn request_delete_query_folder(&mut self, folder: &UiQueryFolderSummary) {
        self.delete_query_folder_confirmation = Some(folder.clone());
        self.saved_queries_error = None;
    }

    pub(super) fn cancel_delete_query_folder(&mut self) {
        if self.delete_query_folder_request.is_none() {
            self.delete_query_folder_confirmation = None;
            self.saved_queries_error = None;
        }
    }

    pub(super) fn delete_query_folder(&mut self) {
        if self.delete_query_folder_request.is_some() {
            return;
        }
        let Some(folder) = &self.delete_query_folder_confirmation else {
            return;
        };
        let request_id = self.bridge.next_request_id();
        match self.bridge.send(UiCommand::DeleteQueryFolder {
            request_id,
            id: folder.id.clone(),
        }) {
            Ok(()) => {
                self.delete_query_folder_request = Some(request_id);
                self.saved_queries_error = None;
            }
            Err(_) => self.saved_queries_error = Some("Runtime command channel is closed".to_owned()),
        }
    }
}
