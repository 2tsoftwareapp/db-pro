use db_pro_core::ports::{DocumentAction, DocumentRecord, DocumentResponse, DocumentUpdateOutcome};
use db_pro_ui::{RequestId, UiCommand};

#[derive(Default)]
pub(super) struct DocumentWorkbenchState {
    pub connection_id: Option<String>,
    pub pending_request: Option<RequestId>,
    pub databases: Vec<String>,
    pub database: Option<String>,
    pub collections: Vec<String>,
    pub collection: Option<String>,
    pub documents: Vec<DocumentRecord>,
    pub selected_document: Option<usize>,
    pub filter: String,
    pub pipeline: String,
    pub edit_field: String,
    pub edit_value: String,
    pub confirm_update: bool,
    pub aggregate_result: bool,
    pub page: u64,
    pub error: Option<String>,
    pub status: Option<String>,
}

impl DocumentWorkbenchState {
    pub fn reset_for_connection(&mut self, connection_id: String) {
        *self = Self { connection_id: Some(connection_id), filter: "{}".into(), pipeline: "[{\"$match\":{}}]".into(), ..Self::default() };
    }

    pub fn command(&mut self, request_id: RequestId, action: DocumentAction) -> Option<UiCommand> {
        let connection_id = self.connection_id.clone()?;
        self.pending_request = Some(request_id);
        self.error = None;
        Some(UiCommand::Document { request_id, connection_id, action })
    }

    pub fn apply(&mut self, request_id: RequestId, connection_id: &str, response: DocumentResponse) -> bool {
        if self.pending_request != Some(request_id) || self.connection_id.as_deref() != Some(connection_id) {
            return false;
        }
        self.pending_request = None;
        self.error = None;
        match response {
            DocumentResponse::Databases(databases) => self.databases = databases,
            DocumentResponse::Collections { database, names } if self.database.as_deref() == Some(&database) => {
                self.collections = names;
            }
            DocumentResponse::Collections { .. } => return false,
            DocumentResponse::Documents(documents) => {
                self.documents = documents;
                self.selected_document = None;
            }
            DocumentResponse::Updated(outcome) => {
                self.confirm_update = false;
                self.status = Some(match outcome {
                    DocumentUpdateOutcome::Updated => "Document updated".into(),
                    DocumentUpdateOutcome::Conflict => "Document changed since it was loaded; refresh before editing".into(),
                    DocumentUpdateOutcome::NotFound => "Document no longer exists".into(),
                    DocumentUpdateOutcome::Unknown => "Write outcome is unknown; refresh before retrying".into(),
                });
                return outcome == DocumentUpdateOutcome::Updated;
            }
        }
        false
    }

    pub fn fail(&mut self, request_id: RequestId, message: String) {
        if self.pending_request == Some(request_id) {
            self.pending_request = None;
            self.error = Some(message);
        }
    }
}

#[cfg(test)]
#[path = "tests/document_workbench_state_tests.rs"]
mod tests;
