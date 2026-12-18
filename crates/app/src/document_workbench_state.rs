use db_pro_core::ports::{DocumentRecord, DocumentResponse, DocumentUpdateOutcome};
use db_pro_ui::RequestId;

#[derive(Default)]
pub(super) struct DocumentWorkbenchState {
    pub(super) connection_id: Option<String>,
    pub(super) pending_request: Option<RequestId>,
    pub(super) databases: Vec<String>,
    pub(super) database: Option<String>,
    pub(super) collections: Vec<String>,
    pub(super) collection: Option<String>,
    pub(super) documents: Vec<DocumentRecord>,
    pub(super) selected_document: Option<usize>,
    pub(super) filter: String,
    pub(super) pipeline: String,
    pub(super) edit_field: String,
    pub(super) edit_value: String,
    pub(super) confirm_update: bool,
    pub(super) aggregate_result: bool,
    pub(super) page: u64,
    pub(super) error: Option<String>,
    pub(super) status: Option<String>,
}

impl DocumentWorkbenchState {
    pub(super) fn reset_for_connection(&mut self, connection_id: String) {
        *self = Self { connection_id: Some(connection_id), filter: "{}".into(), pipeline: "[{\"$match\":{}}]".into(), ..Self::default() };
    }

    pub(super) fn start_request(&mut self, request_id: RequestId) -> Option<String> {
        let connection_id = self.connection_id.clone()?;
        self.pending_request = Some(request_id);
        self.error = None;
        Some(connection_id)
    }

    pub(super) fn apply(&mut self, request_id: RequestId, connection_id: &str, response: DocumentResponse) -> bool {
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

    pub(super) fn fail(&mut self, request_id: RequestId, message: String) {
        if self.pending_request == Some(request_id) {
            self.pending_request = None;
            self.error = Some(message);
        }
    }
}

#[cfg(test)]
#[path = "tests/document_workbench_state_tests.rs"]
mod tests;
