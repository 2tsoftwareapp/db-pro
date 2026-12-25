use super::*;
use crate::domain::schema::{Column, ForeignKey, Index, Sequence, TableDefinitionSql};

fn table(schema: &str, name: &str) -> Table {
    Table {
        name: name.into(),
        schema: schema.into(),
        row_count: None,
    }
}

fn id_column(schema: &str, table: &str) -> Column {
    Column {
        name: "id".into(),
        data_type: "integer".into(),
        table_name: table.into(),
        schema: schema.into(),
        ..Default::default()
    }
}

fn reference(from: &str, to: &str) -> ForeignKey {
    ForeignKey {
        name: format!("{from}_{to}_fk"),
        from_table: from.into(),
        from_columns: vec!["id".into()],
        to_table: to.into(),
        to_columns: vec!["id".into()],
        schema: "app".into(),
        to_schema: "app".into(),
        ..Default::default()
    }
}

fn position(script: &str, needle: &str) -> usize {
    script
        .find(needle)
        .unwrap_or_else(|| panic!("{needle} missing from:\n{script}"))
}

fn catalog() -> IntrospectResult {
    let mut result = IntrospectResult::empty();
    result.tables = vec![
        table("app", "orders"),
        table("app", "customers"),
        table("other", "secret"),
    ];
    result.columns = vec![id_column("app", "orders"), id_column("app", "customers")];
    result.foreign_keys = vec![reference("orders", "customers")];
    result
}

#[test]
fn postgres_script_orders_objects_so_it_can_be_replayed() {
    let mut result = catalog();
    result.sequences = vec![
        Sequence {
            name: "orders_seq".into(),
            schema: "app".into(),
            definition: "CREATE SEQUENCE app.orders_seq;".into(),
            owned_by: Some("app.orders.id".into()),
            ..Default::default()
        },
        Sequence {
            name: "identity_seq".into(),
            schema: "app".into(),
            definition: "CREATE SEQUENCE app.identity_seq;".into(),
            identity: true,
            ..Default::default()
        },
    ];
    result.views = vec![View {
        name: "recent".into(),
        schema: "app".into(),
        definition: "SELECT 1;".into(),
        kind: RelationKind::View,
    }];
    let script = build_schema_ddl(&result, DriverType::Postgres, "app");
    let order = [
        "CREATE SCHEMA IF NOT EXISTS \"app\";",
        "CREATE SEQUENCE app.orders_seq;",
        "CREATE TABLE \"app\".\"customers\"",
        "CREATE TABLE \"app\".\"orders\"",
        "ADD CONSTRAINT \"orders_customers_fk\"",
        "ALTER SEQUENCE \"app\".\"orders_seq\" OWNED BY app.orders.id;",
        "CREATE VIEW \"app\".\"recent\" AS\nSELECT 1;",
    ]
    .map(|needle| position(&script, needle));
    assert!(order.is_sorted(), "{order:?}\n{script}");
    assert!(!script.contains("identity_seq"));
    assert!(!script.contains("secret"));
}

#[test]
fn tables_on_a_foreign_key_cycle_are_all_scripted_once() {
    let mut result = catalog();
    result.foreign_keys.push(reference("customers", "orders"));
    let script = build_schema_ddl(&result, DriverType::Postgres, "app");
    assert_eq!(script.matches("CREATE TABLE").count(), 2);
    assert_eq!(script.matches("ADD CONSTRAINT").count(), 2);
}

fn sqlite_notes() -> IntrospectResult {
    let mut result = IntrospectResult::empty();
    result.tables = vec![table("main", "notes")];
    result.table_definition_sql = vec![TableDefinitionSql {
        schema: "main".into(),
        table_name: "notes".into(),
        sql: "CREATE TABLE notes (id INTEGER PRIMARY KEY AUTOINCREMENT)".into(),
    }];
    let index = |name: &str, origin, definition: &str| Index {
        name: name.into(),
        definition: definition.into(),
        origin,
        table_name: "notes".into(),
        schema: "main".into(),
        ..Default::default()
    };
    result.indexes = vec![
        index("by_id", IndexOrigin::User, "CREATE INDEX by_id ON notes (id)"),
        index("sqlite_autoindex_notes_1", IndexOrigin::UniqueConstraint, ""),
    ];
    result
}

#[test]
fn sqlite_script_keeps_stored_tables_and_adds_user_indexes() {
    let script = build_schema_ddl(&sqlite_notes(), DriverType::SQLite, "main");
    assert!(script.contains("AUTOINCREMENT);\n"));
    assert!(script.contains("CREATE INDEX by_id ON notes (id);"));
    assert!(!script.contains("CREATE SCHEMA"));
    assert!(!script.contains("autoindex"));
}

#[test]
fn stored_sqlite_ddl_is_verbatim_and_lists_user_indexes() {
    let ddl = build_relation_ddl(&sqlite_notes(), DriverType::SQLite, "main", "notes").unwrap();
    assert_eq!(ddl.source, DdlSource::Stored);
    assert_eq!(
        ddl.sql,
        "CREATE TABLE notes (id INTEGER PRIMARY KEY AUTOINCREMENT);\nCREATE INDEX by_id ON notes (id);\n"
    );
}

#[test]
fn ddl_built_from_metadata_says_so() {
    let mut result = catalog();
    let view = |name: &str, definition: &str| View {
        name: name.into(),
        schema: "app".into(),
        definition: definition.into(),
        kind: RelationKind::View,
    };
    result.views = vec![
        view("query_only", "SELECT 1"),
        view("whole", "create view whole as select 1"),
    ];
    let source = |name: &str| {
        build_relation_ddl(&result, DriverType::Postgres, "app", name)
            .unwrap()
            .source
    };
    assert_eq!(source("orders"), DdlSource::Reconstructed);
    assert_eq!(source("query_only"), DdlSource::Reconstructed);
    assert_eq!(source("whole"), DdlSource::Stored);
}
