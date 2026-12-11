use super::*;
use crate::domain::connection::{Connection, ConnectionConfig, MongoConnectionOptions};
use crate::ports::{MockConnectionRepository, MockDocumentConnector};

fn build_service(readonly: bool, driver: DriverType) -> (DocumentService, ConnectionId) {
    let connection = Connection::new(ConnectionConfig {
        driver,
        readonly,
        database: "app".into(),
        mongo: (driver == DriverType::MongoDb).then(|| MongoConnectionOptions {
            uri: "mongodb://localhost/".into(),
        }),
        ..Default::default()
    });
    let id = connection.id;
    let mut repo = MockConnectionRepository::new();
    repo.expect_get().returning(move |_| Ok(Some(connection.clone())));
    let registry = Arc::new(ConnectionRegistry::new());
    registry.register(id, ConnectionHandle(1));
    (
        DocumentService::new(Arc::new(MockDocumentConnector::new()), Box::new(repo), registry),
        id,
    )
}

fn edit_request() -> UpdateDocument {
    UpdateDocument {
        namespace: DocumentNamespace {
            database: "app".into(),
            collection: "items".into(),
        },
        id_bson: vec![1],
        changes: vec![crate::ports::DocumentFieldChange {
            field: "name".into(),
            expected_bson: None,
            replacement_extended_json: Some("\"new\"".into()),
        }],
    }
}

#[tokio::test]
async fn readonly_and_unconfirmed_document_edits_never_reach_provider() {
    let (service, id) = build_service(true, DriverType::MongoDb);
    assert!(matches!(
        service.update_one(&id, &edit_request(), true).await,
        Err(DbError::Unsupported(_))
    ));
    let (service, id) = build_service(false, DriverType::MongoDb);
    assert!(matches!(
        service.update_one(&id, &edit_request(), false).await,
        Err(DbError::Validation(_))
    ));
}

#[tokio::test]
async fn sql_connection_cannot_call_document_provider() {
    let (service, id) = build_service(false, DriverType::Postgres);
    assert!(matches!(
        service.list_databases(&id).await,
        Err(DbError::Unsupported(_))
    ));
}
