use super::*;

pub(super) struct SaveQueryArgs {
    pub(super) request_id: RuntimeRequestId,
    pub(super) connection_id: String,
    pub(super) saved_query_id: Option<String>,
    pub(super) name: String,
    pub(super) sql: String,
    pub(super) folder: Option<String>,
}

impl Worker {
    pub(super) async fn list_query_folders(&self, request_id: RuntimeRequestId, connection_id: String) {
        let event = match self.runtime.query_api().list_folders(&connection_id).await {
            Ok(folders) => RuntimeEvent::QueryFoldersLoaded {
                request_id,
                folders: folders
                    .into_iter()
                    .map(|folder| crate::QueryFolderSummary {
                        id: folder.id.to_string(),
                        name: folder.name,
                    })
                    .collect(),
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn list_saved_queries(&self, request_id: RuntimeRequestId, connection_id: String) {
        let event = match self.runtime.query_api().list_saved_queries(&connection_id).await {
            Ok(queries) => RuntimeEvent::SavedQueriesLoaded {
                request_id,
                queries: queries
                    .into_iter()
                    .map(|query| crate::SavedQuerySummary {
                        id: query.id.to_string(),
                        name: query.name,
                        sql: query.sql,
                        folder: query.folder,
                    })
                    .collect(),
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn load_query_history(&self, request_id: RuntimeRequestId, connection_id: String, limit: u32) {
        let event = match self.runtime.query_api().history(&connection_id, limit).await {
            Ok(entries) => RuntimeEvent::QueryHistoryLoaded { request_id, entries },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn save_query(&self, args: SaveQueryArgs) {
        let SaveQueryArgs {
            request_id,
            connection_id,
            saved_query_id,
            name,
            sql,
            folder,
        } = args;
        let event = match self
            .runtime
            .query_api()
            .save_query_with_id(
                &connection_id,
                saved_query_id.as_deref(),
                &name,
                &sql,
                folder.as_deref(),
            )
            .await
        {
            Ok(query) => RuntimeEvent::QuerySaved {
                request_id,
                query: crate::SavedQuerySummary {
                    id: query.id.to_string(),
                    name: query.name,
                    sql: query.sql,
                    folder: query.folder,
                },
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn create_query_folder(&self, request_id: RuntimeRequestId, connection_id: String, name: String) {
        let event = match self.runtime.query_api().create_folder(&connection_id, &name).await {
            Ok(_) => RuntimeEvent::OperationCompleted {
                request_id,
                operation: "query-folder.created",
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.message,
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn rename_saved_query(&self, request_id: RuntimeRequestId, id: String, name: String) {
        let event = match uuid::Uuid::parse_str(&id) {
            Ok(id) => match self.runtime.query_api().rename_saved_query(&id, &name).await {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "query.renamed",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.to_string(),
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn delete_saved_query(&self, request_id: RuntimeRequestId, id: String) {
        let event = match uuid::Uuid::parse_str(&id) {
            Ok(id) => match self.runtime.query_api().delete_saved_query(&id).await {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "query.deleted",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.to_string(),
            },
        };
        let _ = self.event_tx.send(event).await;
    }

    pub(super) async fn delete_query_folder(&self, request_id: RuntimeRequestId, id: String) {
        let event = match uuid::Uuid::parse_str(&id) {
            Ok(id) => match self.runtime.query_api().delete_folder(&id).await {
                Ok(()) => RuntimeEvent::OperationCompleted {
                    request_id,
                    operation: "query-folder.deleted",
                },
                Err(error) => RuntimeEvent::Failed {
                    request_id,
                    message: error.message,
                },
            },
            Err(error) => RuntimeEvent::Failed {
                request_id,
                message: error.to_string(),
            },
        };
        let _ = self.event_tx.send(event).await;
    }
}
