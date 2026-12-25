use super::*;
use crate::application::registry::ConnectionRegistry;
use crate::application::result_export::ExportFormat;
use crate::application::DriverDialect;
use crate::domain::connection::{ConnectionConfig, ConnectionHandle};
use crate::domain::query::CellValue;
use crate::ports::{MockConnectionRepository, MockDbConnector};
use std::path::PathBuf;

fn service(connector: MockDbConnector) -> (ExportService, ConnectionId) {
    let connection_id = ConnectionId::new();
    let registry = Arc::new(ConnectionRegistry::new());
    registry.register(connection_id, ConnectionHandle(1));
    let mut connections = MockConnectionRepository::new();
    connections.expect_get_config().returning(|_| {
        let config: ConnectionConfig = serde_json::from_value(serde_json::json!({
            "name": "test", "host": "localhost", "port": 5432, "database": "test", "username": "user",
            "driver": DriverType::Postgres, "ssl_mode": "disable"
        }))
        .expect("connection config");
        Ok(Some(config))
    });
    (
        ExportService::new(Box::new(connector), registry, Box::new(connections)),
        connection_id,
    )
}

fn destination() -> PathBuf {
    std::env::temp_dir().join(format!("db-pro-stream-{}.csv", uuid::Uuid::new_v4()))
}

fn job(path: &Path) -> ExportJob<'_> {
    ExportJob {
        settings: ExportSettings::new(ExportFormat::Csv, "people", DriverType::Postgres),
        path,
        replace: false,
        revocation: ExecutionRevocation::default(),
        progress: Arc::new(|_| {}),
    }
}

fn query(sql: &str) -> ExportSource {
    ExportSource::Query {
        sql: sql.into(),
        params: vec![],
        schema: None,
    }
}

fn id_column() -> [ColumnMeta; 1] {
    [ColumnMeta {
        name: "id".into(),
        data_type: "int".into(),
        nullable: false,
    }]
}

#[tokio::test]
async fn a_table_is_read_with_its_filter_and_order_but_without_a_page() {
    let mut connector = MockDbConnector::new();
    connector
        .expect_dialect()
        .returning(|_| Ok(Box::new(DriverDialect::from_name("postgres"))));
    connector
        .expect_stream_query()
        .withf(|_, sql, params, _, _| {
            sql == "SELECT * FROM \"public\".\"people\" ORDER BY \"id\" ASC" && params.is_empty()
        })
        .returning(|_, _, _, sink, _| {
            sink.begin(&id_column())?;
            sink.row(&Row(vec![CellValue::Int64(1)]))?;
            sink.row(&Row(vec![CellValue::Int64(2)]))
        });
    let (service, connection_id) = service(connector);
    let path = destination();
    let source = ExportSource::Table {
        schema: "public".into(),
        table: "people".into(),
        condition: None,
        sorts: vec![SortClause {
            column: "id".into(),
            direction: sql_builder::SortDir::Asc,
        }],
    };
    let summary = service
        .stream_to_file(&connection_id, source, job(&path))
        .await
        .expect("export");
    assert_eq!(summary, ExportSummary { rows: 2, bytes: 7 });
    assert_eq!(std::fs::read_to_string(&path).expect("file"), "id\n1\n2\n");
    std::fs::remove_file(path).expect("cleanup");
}

#[tokio::test]
async fn a_statement_that_could_change_data_never_reaches_the_connector() {
    for sql in [
        "DELETE FROM people WHERE id = 1",
        "INSERT INTO people VALUES (1) RETURNING id",
        "SELECT 1; SELECT 2",
        "WITH gone AS (DELETE FROM people RETURNING id) SELECT * FROM gone",
    ] {
        let (service, connection_id) = service(MockDbConnector::new());
        let path = destination();
        assert!(
            service
                .stream_to_file(&connection_id, query(sql), job(&path))
                .await
                .is_err(),
            "{sql}"
        );
        assert!(!path.exists());
    }
}

#[tokio::test]
async fn a_read_that_fails_half_way_leaves_no_file() {
    let mut connector = MockDbConnector::new();
    connector.expect_stream_query().returning(|_, _, _, sink, _| {
        sink.begin(&id_column())?;
        sink.row(&Row(vec![CellValue::Int64(1)]))?;
        Err(DbError::ConnectionLost("gone".into()))
    });
    let (service, connection_id) = service(connector);
    let path = destination();
    let result = service
        .stream_to_file(&connection_id, query("SELECT id FROM people"), job(&path))
        .await;
    assert!(matches!(result, Err(DbError::ConnectionLost(_))));
    assert!(!path.exists());
}

#[tokio::test]
async fn an_export_stopped_at_the_last_row_is_not_published() {
    let mut connector = MockDbConnector::new();
    connector.expect_stream_query().returning(|_, _, _, sink, revocation| {
        sink.begin(&id_column())?;
        revocation.revoke();
        Ok(())
    });
    let (service, connection_id) = service(connector);
    let path = destination();
    let result = service
        .stream_to_file(&connection_id, query("SELECT id FROM people"), job(&path))
        .await;
    assert!(matches!(result, Err(DbError::QueryCancelled)));
    assert!(!path.exists());
}

#[tokio::test]
async fn an_unfinished_file_is_gone_even_while_the_connector_still_holds_the_sink() {
    let held = Arc::new(Mutex::new(None));
    let holder = Arc::clone(&held);
    let mut connector = MockDbConnector::new();
    connector.expect_stream_query().returning(move |_, _, _, sink, _| {
        sink.begin(&id_column())?;
        *holder.lock().expect("holder") = Some(sink);
        Err(DbError::QueryCancelled)
    });
    let (service, connection_id) = service(connector);
    let folder = std::env::temp_dir().join(format!("db-pro-stream-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&folder).expect("folder");
    let result = service
        .stream_to_file(
            &connection_id,
            query("SELECT id FROM people"),
            job(&folder.join("ids.csv")),
        )
        .await;
    assert!(matches!(result, Err(DbError::QueryCancelled)));
    assert!(held.lock().expect("holder").is_some());
    assert_eq!(std::fs::read_dir(&folder).expect("folder").count(), 0);
    std::fs::remove_dir_all(&folder).expect("cleanup");
}
