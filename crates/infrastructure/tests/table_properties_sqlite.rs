//! Table properties on SQLite: read, plan, apply, read again.

use std::sync::Arc;

use db_pro_core::application::table_design::plan_design;
use db_pro_core::domain::connection::{ConnectionConfig, ConnectionHandle, DriverType, SslMode};
use db_pro_core::domain::table_design::{ChangeOptions, DesignTarget, ObjectChange, StagedChange, TableChange};
use db_pro_core::domain::table_properties::{ColumnSpec, ConstraintKind, IndexSpec, TableProperties, TriggerSpec};
use db_pro_core::ports::{DbConnector, TablePropertiesReader};
use db_pro_infrastructure::sqlite::connector::SQLiteConnector;
use db_pro_infrastructure::sqlite::table_properties::SqliteTablePropertiesReader;

struct Fixture {
    connector: Arc<SQLiteConnector>,
    handle: ConnectionHandle,
    reader: SqliteTablePropertiesReader,
}

impl Fixture {
    async fn new() -> Self {
        let config = ConnectionConfig {
            name: "table-properties".into(),
            host: String::new(),
            port: 0,
            database: ":memory:".into(),
            username: String::new(),
            driver: DriverType::SQLite,
            ssl_mode: SslMode::Disable,
            ssh_tunnel: None,
            ssh_profile_id: None,
            ssl_root_cert_path: None,
            ssl_client_cert_path: None,
            ssl_client_key_path: None,
            query_timeout_ms: 10_000,
            max_rows: 1_000,
            color: None,
            tags: vec![],
            group: None,
            favorite: false,
            environment: Default::default(),
            readonly: false,
            create_if_missing: false,
            mongo: None,
        };
        let connector = Arc::new(SQLiteConnector::new());
        let handle = connector.connect(&config, "").await.expect("connect");
        let fixture = Self {
            reader: SqliteTablePropertiesReader::new(Arc::clone(&connector) as Arc<dyn DbConnector>),
            connector,
            handle,
        };
        fixture
            .run(&[
                "CREATE TABLE people (id INTEGER PRIMARY KEY)",
                "CREATE TABLE \"my notes\" (id INTEGER PRIMARY KEY, owner INTEGER REFERENCES people ON DELETE CASCADE, \
                 kind TEXT NOT NULL UNIQUE, body TEXT DEFAULT 'x', CONSTRAINT short CHECK (length(body) < 90))",
                "CREATE INDEX by_owner ON \"my notes\" (owner, kind DESC) WHERE owner > 0",
                "CREATE TRIGGER touch AFTER UPDATE OF body ON \"my notes\" WHEN new.id > 0 BEGIN SELECT 1; END",
                "INSERT INTO people VALUES (1), (2)",
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 100) \
                 INSERT INTO \"my notes\" (owner, kind) SELECT 1 + i % 2, 'k' || i FROM n",
            ])
            .await;
        fixture
    }

    async fn run(&self, statements: &[&str]) {
        let statements: Vec<_> = statements.iter().map(|&sql| sql.to_owned()).collect();
        self.connector
            .execute_batch(&self.handle, &statements)
            .await
            .unwrap_or_else(|error| panic!("{error}\n{statements:?}"));
    }

    async fn read(&self) -> TableProperties {
        self.reader.read(&self.handle, "main", "my notes").await.expect("read")
    }

    async fn apply(&self, change: TableChange) -> TableProperties {
        let target = DesignTarget {
            driver: DriverType::SQLite,
            schema: "main".into(),
            table: "my notes".into(),
            columns: self
                .read()
                .await
                .columns
                .into_iter()
                .map(|column| column.name)
                .collect(),
        };
        let staged = StagedChange {
            change,
            options: ChangeOptions::default(),
        };
        let plan = plan_design(&target, &[staged]).expect("plan");
        let statements: Vec<_> = plan.transactional.iter().map(String::as_str).collect();
        self.run(&statements).await;
        self.read().await
    }
}

#[tokio::test]
async fn reads_every_section() {
    let table = Fixture::new().await.read().await;
    assert_eq!(table.columns.len(), 4);
    let kinds: Vec<_> = table
        .constraints
        .iter()
        .map(|constraint| constraint.spec.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            ConstraintKind::PrimaryKey,
            ConstraintKind::Unique,
            ConstraintKind::Check
        ]
    );
    assert_eq!(table.constraints[2].spec.expression, "length(body) < 90");
    assert_eq!(table.foreign_keys[0].spec.ref_columns, ["id"]);
    // The only index on the column is partial, so it does not cover the key.
    assert!(!table.foreign_keys[0].indexed);
    let index = table.indexes.iter().find(|index| index.spec.name == "by_owner");
    assert_eq!(index.expect("index").spec.predicate.as_deref(), Some("owner > 0"));
    assert_eq!(table.triggers[0].spec.events, "UPDATE OF body");
    assert!(table.access.is_none());
    assert!(table.overview.statistics_are_stale());
}

#[tokio::test]
async fn analyze_fills_the_estimates() {
    let fixture = Fixture::new().await;
    fixture.run(&["ANALYZE \"main\".\"my notes\""]).await;
    let table = fixture.read().await;
    assert_eq!(table.overview.estimated_rows, Some(100));
    let owner = table.statistics.iter().find(|s| s.column == "owner").expect("owner");
    assert_eq!(owner.distinct, Some(2.0));
    assert!(!table.overview.statistics_are_stale());
}

#[tokio::test]
async fn applied_changes_read_back_as_planned() {
    let fixture = Fixture::new().await;
    let column = ColumnSpec {
        name: "pinned at".into(),
        data_type: "INTEGER".into(),
        default: Some("0".into()),
        ..ColumnSpec::default()
    };
    let table = fixture
        .apply(TableChange::Column(ObjectChange::Create(column.clone())))
        .await;
    assert_eq!(table.columns.last(), Some(&column));

    let from = table
        .indexes
        .iter()
        .find(|index| index.spec.name == "by_owner")
        .expect("index")
        .spec
        .clone();
    let to = IndexSpec {
        name: "by_pin".into(),
        keys: "\"pinned at\", owner".into(),
        predicate: None,
        ..from.clone()
    };
    let table = fixture
        .apply(TableChange::Index(ObjectChange::Alter { from, to: to.clone() }))
        .await;
    assert!(table.indexes.iter().any(|index| index.spec == to));
    assert!(table.foreign_keys.iter().all(|key| !key.indexed));

    let from = table.triggers[0].spec.clone();
    let to = TriggerSpec {
        events: "DELETE".into(),
        condition: None,
        action: "SELECT 1; SELECT 2;".into(),
        ..from.clone()
    };
    let table = fixture
        .apply(TableChange::Trigger(ObjectChange::Alter { from, to: to.clone() }))
        .await;
    assert_eq!(table.triggers[0].spec, to);
}
