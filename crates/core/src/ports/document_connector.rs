use async_trait::async_trait;

use crate::domain::connection::ConnectionHandle;
use crate::domain::error::DbError;

/// A BSON document at the application boundary. `bson` is the original
/// encoded document; `extended_json` is for presentation only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentRecord {
    pub bson: Vec<u8>,
    pub extended_json: String,
    pub id_bson: Option<Vec<u8>>,
    pub fields: Vec<DocumentField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentField {
    pub name: String,
    pub bson: Vec<u8>,
    pub extended_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentConnectionConfig {
    /// A credential-free mongodb:// or mongodb+srv:// connection string.
    pub uri: String,
    pub username: Option<String>,
    pub default_database: Option<String>,
    pub readonly: bool,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentNamespace {
    pub database: String,
    pub collection: String,
}

impl DocumentNamespace {
    pub fn validate(&self) -> Result<(), DbError> {
        if self.database.is_empty() || self.collection.is_empty() {
            return Err(DbError::Validation("database and collection are required".into()));
        }
        if self.database.contains('\0') || self.collection.contains('\0') {
            return Err(DbError::Validation("namespace cannot contain NUL".into()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindDocuments {
    pub namespace: DocumentNamespace,
    pub filter: String,
    pub sort: Option<String>,
    pub projection: Option<String>,
    pub limit: u32,
    pub skip: u64,
}

impl FindDocuments {
    pub fn validate(&self) -> Result<(), DbError> {
        self.namespace.validate()?;
        if !(1..=10_000).contains(&self.limit) {
            return Err(DbError::Validation("document limit must be between 1 and 10000".into()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentFieldChange {
    pub field: String,
    /// The value from the displayed document, if the field existed.
    pub expected_bson: Option<Vec<u8>>,
    /// Canonical Extended JSON for the replacement; `None` removes the field.
    pub replacement_extended_json: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateDocument {
    pub namespace: DocumentNamespace,
    pub id_bson: Vec<u8>,
    pub changes: Vec<DocumentFieldChange>,
}

impl UpdateDocument {
    pub fn validate(&self) -> Result<(), DbError> {
        self.namespace.validate()?;
        if self.id_bson.is_empty() || self.changes.is_empty() {
            return Err(DbError::Validation("document id and field changes are required".into()));
        }
        let mut fields = std::collections::HashSet::new();
        for change in &self.changes {
            if change.field.is_empty()
                || change.field == "_id"
                || change.field.starts_with('$')
                || change.field.contains(['.', '\0'])
                || !fields.insert(&change.field)
            {
                return Err(DbError::Validation(format!(
                    "unsafe or duplicate document field: {}",
                    change.field
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentUpdateOutcome {
    Updated,
    Conflict,
    NotFound,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentAction {
    Changes(crate::domain::change_journal::ChangeCommand),
    ListDatabases,
    ListCollections {
        database: String,
    },
    Find(FindDocuments),
    Aggregate {
        namespace: DocumentNamespace,
        pipeline: String,
        limit: u32,
    },
    Update {
        request: UpdateDocument,
        confirmed: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentResponse {
    Databases(Vec<String>),
    Collections { database: String, names: Vec<String> },
    Documents(Vec<DocumentRecord>),
    Updated(DocumentUpdateOutcome),
}

/// Document providers have their own operations; they do not implement SQL
/// queries, table introspection, or a placeholder SQL dialect.
#[cfg_attr(test, mockall::automock)]
#[allow(clippy::result_large_err)]
#[async_trait]
pub trait DocumentConnector: Send + Sync {
    async fn connect(&self, config: &DocumentConnectionConfig, password: &str) -> Result<ConnectionHandle, DbError>;
    async fn disconnect(&self, handle: &ConnectionHandle) -> Result<(), DbError>;
    async fn test_connection(&self, config: &DocumentConnectionConfig, password: &str) -> Result<(), DbError>;
    async fn list_databases(&self, handle: &ConnectionHandle) -> Result<Vec<String>, DbError>;
    async fn list_collections(&self, handle: &ConnectionHandle, database: &str) -> Result<Vec<String>, DbError>;
    async fn find(&self, handle: &ConnectionHandle, request: &FindDocuments) -> Result<Vec<DocumentRecord>, DbError>;
    async fn aggregate(
        &self,
        handle: &ConnectionHandle,
        namespace: &DocumentNamespace,
        pipeline: &str,
        limit: u32,
    ) -> Result<Vec<DocumentRecord>, DbError>;
    async fn update_one(
        &self,
        handle: &ConnectionHandle,
        request: &UpdateDocument,
    ) -> Result<DocumentUpdateOutcome, DbError>;
}

#[cfg(test)]
#[path = "tests/document_connector_tests.rs"]
mod tests;
