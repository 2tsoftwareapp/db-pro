use super::*;

impl Worker {
    pub(super) fn document(
        &self,
        request_id: RuntimeRequestId,
        connection_id: String,
        action: db_pro_core::ports::DocumentAction,
    ) {
        let runtime = self.runtime.clone();
        let event_tx = self.event_tx.clone();
        tokio::spawn(async move {
            let event = match db_pro_core::domain::connection::ConnectionId::parse(&connection_id) {
                Ok(id) => match document_request(&runtime, id, action).await {
                    Ok(response) => RuntimeEvent::Document {
                        request_id,
                        connection_id,
                        response,
                    },
                    Err(error) => RuntimeEvent::DocumentFailed {
                        request_id,
                        message: error.to_string(),
                    },
                },
                Err(_) => RuntimeEvent::DocumentFailed {
                    request_id,
                    message: "invalid connection ID".into(),
                },
            };
            let _ = event_tx.send(event).await;
        });
    }
}

pub(super) async fn document_request(
    runtime: &DbProRuntime,
    id: db_pro_core::domain::connection::ConnectionId,
    action: db_pro_core::ports::DocumentAction,
) -> Result<db_pro_core::ports::DocumentResponse, db_pro_core::domain::error::DbError> {
    use db_pro_core::{
        domain::error::DbError,
        ports::{DbConnector, DocumentAction, DocumentRecord, DocumentResponse},
    };
    let DocumentAction::Changes(command) = action else {
        return runtime.documents().execute(&id, action).await;
    };
    let handle = runtime
        .registry()
        .get(&id)
        .ok_or_else(|| DbError::ConnectionFailed("Connect before opening Changes".into()))?;
    let event = runtime.connector().change(&handle, command).await?;
    let extended_json = serde_json::to_string(&event).map_err(|e| DbError::Internal(e.to_string()))?;
    Ok(DocumentResponse::Documents(vec![DocumentRecord {
        extended_json,
        bson: vec![],
        id_bson: None,
        fields: vec![],
    }]))
}
