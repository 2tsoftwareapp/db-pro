use std::sync::Arc;

use crate::application::registry::ConnectionRegistry;
use crate::domain::connection::{ConnectionHandle, ConnectionId, DriverType};
use crate::domain::error::DbError;
use crate::ports::{
    ConnectionRepository, DocumentAction, DocumentConnector, DocumentNamespace, DocumentRecord, DocumentResponse,
    DocumentUpdateOutcome, FindDocuments, UpdateDocument,
};

pub struct DocumentService {
    connector: Arc<dyn DocumentConnector>,
    connections: Box<dyn ConnectionRepository>,
    registry: Arc<ConnectionRegistry>,
}

impl DocumentService {
    pub fn new(
        connector: Arc<dyn DocumentConnector>,
        connections: Box<dyn ConnectionRepository>,
        registry: Arc<ConnectionRegistry>,
    ) -> Self {
        Self {
            connector,
            connections,
            registry,
        }
    }

    async fn handle(&self, id: &ConnectionId, write: bool) -> Result<ConnectionHandle, DbError> {
        let connection = self
            .connections
            .get(id)
            .await?
            .ok_or_else(|| DbError::NotFound(format!("connection {id}")))?;
        if connection.config.driver != DriverType::MongoDb {
            return Err(DbError::Unsupported("connection is not a document provider".into()));
        }
        if write && connection.config.readonly {
            return Err(DbError::Unsupported("connection is read-only".into()));
        }
        self.registry
            .get(id)
            .ok_or_else(|| DbError::ConnectionFailed(format!("connection {id} is not active")))
    }

    pub async fn list_databases(&self, id: &ConnectionId) -> Result<Vec<String>, DbError> {
        let handle = self.handle(id, false).await?;
        self.connector.list_databases(&handle).await
    }

    pub async fn list_collections(&self, id: &ConnectionId, database: &str) -> Result<Vec<String>, DbError> {
        let handle = self.handle(id, false).await?;
        self.connector.list_collections(&handle, database).await
    }

    pub async fn find(&self, id: &ConnectionId, request: &FindDocuments) -> Result<Vec<DocumentRecord>, DbError> {
        request.validate()?;
        let handle = self.handle(id, false).await?;
        self.connector.find(&handle, request).await
    }

    pub async fn aggregate(
        &self,
        id: &ConnectionId,
        namespace: &DocumentNamespace,
        pipeline: &str,
        limit: u32,
    ) -> Result<Vec<DocumentRecord>, DbError> {
        namespace.validate()?;
        let handle = self.handle(id, false).await?;
        self.connector.aggregate(&handle, namespace, pipeline, limit).await
    }

    pub async fn update_one(
        &self,
        id: &ConnectionId,
        request: &UpdateDocument,
        confirmed: bool,
    ) -> Result<DocumentUpdateOutcome, DbError> {
        if !confirmed {
            return Err(DbError::Validation("document update requires confirmation".into()));
        }
        request.validate()?;
        let handle = self.handle(id, true).await?;
        self.connector.update_one(&handle, request).await
    }

    pub async fn execute(&self, id: &ConnectionId, action: DocumentAction) -> Result<DocumentResponse, DbError> {
        match action {
            DocumentAction::Changes(_) => Err(DbError::Unsupported("Changes require a SQL connection".into())),
            DocumentAction::ListDatabases => self.list_databases(id).await.map(DocumentResponse::Databases),
            DocumentAction::ListCollections { database } => {
                let names = self.list_collections(id, &database).await?;
                Ok(DocumentResponse::Collections { database, names })
            }
            DocumentAction::Find(request) => self.find(id, &request).await.map(DocumentResponse::Documents),
            DocumentAction::Aggregate {
                namespace,
                pipeline,
                limit,
            } => self
                .aggregate(id, &namespace, &pipeline, limit)
                .await
                .map(DocumentResponse::Documents),
            DocumentAction::Update { request, confirmed } => self
                .update_one(id, &request, confirmed)
                .await
                .map(DocumentResponse::Updated),
        }
    }
}

#[cfg(test)]
#[path = "tests/document_service_tests.rs"]
mod tests;
