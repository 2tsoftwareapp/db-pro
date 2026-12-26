pub mod backup_engine;
pub mod connection_repository;
pub mod db_connector;
pub mod dialect;
pub mod document_connector;
pub mod introspection_cache;
pub mod keyvalue_connector;
pub mod monitoring;
pub mod provider_factory;
pub mod query_history_repository;
pub mod rls_manager;
pub mod row_sink;
pub mod run_config_repository;
pub mod saved_query_repository;
pub mod secret_store;
pub mod settings_repository;
pub mod table_properties_reader;
pub mod user_manager;
pub mod workspace_repository;

pub use backup_engine::BackupEngine;
pub use connection_repository::ConnectionRepository;
pub use db_connector::{
    DbConnector, ExecutionRevocation, ParameterizedTransactionStatement, TransactionFailure, TransactionFailureOutcome,
    TransactionFailurePhase, TransactionStatementResult,
};
pub use dialect::SqlDialect;
#[cfg(test)]
pub use document_connector::MockDocumentConnector;
pub use document_connector::{
    DocumentAction, DocumentConnectionConfig, DocumentConnector, DocumentField, DocumentFieldChange, DocumentNamespace,
    DocumentRecord, DocumentResponse, DocumentUpdateOutcome, FindDocuments, UpdateDocument,
};
pub use introspection_cache::IntrospectionCache;
pub use keyvalue_connector::{
    authorize_redis_command, is_destructive_redis_command, KeyValueConnector, RedisConnectionConfig, RedisKeyEntry,
    RedisScanPage, RedisValueType,
};
pub use monitoring::MonitoringPort;
pub use provider_factory::ProviderFactory;
pub use query_history_repository::{NewQueryHistory, QueryHistoryRepository};
pub use rls_manager::RlsManager;
pub use row_sink::{RowSink, SharedRowSink};
pub use run_config_repository::RunConfigRepository;
pub use saved_query_repository::SavedQueryRepository;
pub use secret_store::SecretStore;
pub use settings_repository::SettingsRepository;
pub use table_properties_reader::TablePropertiesReader;
pub use user_manager::UserManager;
pub use workspace_repository::WorkspaceRepository;

#[cfg(test)]
pub use backup_engine::MockBackupEngine;
#[cfg(test)]
pub use connection_repository::MockConnectionRepository;
#[cfg(test)]
pub use db_connector::MockDbConnector;
#[cfg(test)]
pub use introspection_cache::MockIntrospectionCache;
#[cfg(test)]
pub use monitoring::MockMonitoringPort;
#[cfg(test)]
pub use query_history_repository::MockQueryHistoryRepository;
#[cfg(test)]
pub use rls_manager::MockRlsManager;
#[cfg(test)]
pub use run_config_repository::MockRunConfigRepository;
#[cfg(test)]
pub use saved_query_repository::MockSavedQueryRepository;
#[cfg(test)]
pub use secret_store::MockSecretStore;
#[cfg(test)]
pub use table_properties_reader::MockTablePropertiesReader;
#[cfg(test)]
pub use user_manager::MockUserManager;
