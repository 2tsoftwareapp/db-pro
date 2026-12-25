use super::*;
use crate::domain::connection::{ConnectionConfig, ConnectionHandle, SslMode};
use crate::ports::{MockConnectionRepository, MockDbConnector, MockIntrospectionCache, MockTablePropertiesReader};

fn config(readonly: bool) -> ConnectionConfig {
    // cc-scan:allow DUPLICATE_BLOCK — a config literal has one line per field
    ConnectionConfig {
        name: "shop".into(),
        host: "localhost".into(),
        port: 5432,
        database: "shop".into(),
        username: "app".into(),
        driver: DriverType::Postgres,
        ssl_mode: SslMode::Disable,
        ssh_tunnel: None,
        ssh_profile_id: None,
        ssl_root_cert_path: None,
        ssl_client_cert_path: None,
        ssl_client_key_path: None,
        query_timeout_ms: 30_000,
        max_rows: 500,
        color: None,
        tags: vec![],
        group: None,
        favorite: false,
        environment: Default::default(),
        readonly,
        create_if_missing: false,
        mongo: None,
    }
}

fn service(connector: MockDbConnector, readonly: bool) -> (TableDesignService, ConnectionId) {
    let id = ConnectionId::new();
    let registry = Arc::new(ConnectionRegistry::new());
    registry.register(id, ConnectionHandle(1));
    let mut cache = MockIntrospectionCache::new();
    cache.expect_invalidate().returning(|_| Ok(()));
    let mut connections = MockConnectionRepository::new();
    connections
        .expect_get_config()
        .returning(move |_| Ok(Some(config(readonly))));
    let schema = Arc::new(SchemaService::new(
        Box::new(connector),
        Box::new(cache),
        Arc::clone(&registry),
        Box::new(connections),
    ));
    let mut postgres = MockTablePropertiesReader::new();
    postgres.expect_read().returning(|_, schema, table| {
        Ok(TableProperties {
            schema: schema.into(),
            table: table.into(),
            ..TableProperties::default()
        })
    });
    let sqlite = Box::new(MockTablePropertiesReader::new());
    (
        TableDesignService::new(schema, registry, Box::new(postgres), sqlite),
        id,
    )
}

fn plan(transactional: &[&str], standalone: &[&str]) -> DesignPlan {
    let owned = |list: &[&str]| list.iter().map(|&sql| sql.to_owned()).collect();
    DesignPlan {
        transactional: owned(transactional),
        standalone: owned(standalone),
        ..DesignPlan::default()
    }
}

#[tokio::test]
async fn the_reader_of_the_engine_answers() {
    let (service, id) = service(MockDbConnector::new(), false);
    let table = service.load(&id, "public", "orders").await.expect("table");
    assert_eq!(table.table, "orders");
}

#[tokio::test]
async fn a_failed_transaction_applied_nothing() {
    let mut connector = MockDbConnector::new();
    connector
        .expect_execute_batch()
        .returning(|_, _| Err(DbError::QueryFailed("boom".into())));
    let (service, id) = service(connector, false);
    let plan = plan(
        &["ALTER TABLE t ADD COLUMN a int"],
        &["CREATE INDEX CONCURRENTLY i ON t (a)"],
    );
    let failure = service.apply(&id, &plan).await.expect_err("failure");
    assert_eq!(failure.applied, 0);
    assert!(failure.message.contains("boom"));
}

#[tokio::test]
async fn a_failed_standalone_statement_reports_what_stayed() {
    let mut connector = MockDbConnector::new();
    connector.expect_execute_batch().times(1).returning(|_, _| Ok(0));
    connector.expect_execute().returning(|_, sql, _| {
        if sql.starts_with("DROP") {
            Err(DbError::QueryFailed("in use".into()))
        } else {
            Ok(0)
        }
    });
    let (service, id) = service(connector, false);
    let plan = plan(
        &["ALTER TABLE t ADD COLUMN a int"],
        &[
            "CREATE INDEX CONCURRENTLY i ON t (a)",
            "DROP INDEX CONCURRENTLY old",
            "ALTER INDEX i RENAME TO old",
        ],
    );
    let failure = service.apply(&id, &plan).await.expect_err("failure");
    assert_eq!(failure.applied, 2);
}

#[tokio::test]
async fn a_read_only_connection_refuses_both_kinds() {
    let (service, id) = service(MockDbConnector::new(), true);
    for plan in [
        plan(&["DROP TABLE t"], &[]),
        plan(&[], &["DROP INDEX CONCURRENTLY i"]),
        plan(&["ANALYZE t"], &[]),
    ] {
        assert!(service.apply(&id, &plan).await.is_err(), "{plan:?}");
    }
}

#[tokio::test]
async fn an_empty_plan_is_refused() {
    let (service, id) = service(MockDbConnector::new(), false);
    assert!(service.apply(&id, &DesignPlan::default()).await.is_err());
}
