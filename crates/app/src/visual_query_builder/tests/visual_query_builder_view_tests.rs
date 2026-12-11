//! Tests for `../visual_query_builder_view.rs`.
use super::*;

fn connection(id: &str, driver: &str) -> UiConnectionSummary {
    UiConnectionSummary {
        id: id.to_owned(),
        name: id.to_owned(),
        host: String::new(),
        port: 0,
        database: String::new(),
        username: String::new(),
        driver: driver.to_owned(),
        ssl_mode: crate::UiSslMode::Disable,
        readonly: false,
        create_if_missing: false,
        mongo_uri: None,
        tags: Vec::new(),
        group: None,
        favorite: false,
        environment: db_pro_core::domain::connection::ConnectionEnvironment::Development,
    }
}

fn app_with_document_bound_to_sqlite() -> DbProApp {
    let mut app = DbProApp::default();
    app.connection.catalog.connections = vec![connection("pg", "postgresql"), connection("sqlite", "sqlite")];
    app.connection.lifecycle.active_connection_id = Some("pg".to_owned());
    app.set_document_connection(0, Some("sqlite".to_owned()));
    app
}

#[test]
fn dialect_uses_the_document_bound_driver() {
    let app = app_with_document_bound_to_sqlite();

    assert_eq!(app.visual_builder_dialect(), BuilderDialect::Sqlite);
    assert_eq!(app.editor_dialect(), crate::editor::SqlDialect::SQLite);
}

fn table(schema: &str, name: &str) -> crate::UiTableSummary {
    crate::UiTableSummary {
        schema: schema.to_owned(),
        name: name.to_owned(),
        row_count: None,
        columns: Vec::new(),
        foreign_keys: Vec::new(),
    }
}

#[test]
fn explorer_catalog_is_withheld_when_the_document_is_bound_elsewhere() {
    let mut app = app_with_document_bound_to_sqlite();
    app.schema.explorer.schema.table_details = vec![table("public", "pg_only_table")];

    let (tables, views) = visual_builder_catalog(&app.schema.explorer.schema, app.active_query_uses_explorer_connection());

    assert!(tables.is_empty());
    assert!(views.is_empty());
}

#[test]
fn explorer_catalog_is_available_for_the_connection_it_describes() {
    let mut app = app_with_document_bound_to_sqlite();
    app.schema.explorer.schema.table_details = vec![table("public", "pg_table")];
    app.set_document_connection(0, Some("pg".to_owned()));

    let (tables, _) = visual_builder_catalog(&app.schema.explorer.schema, app.active_query_uses_explorer_connection());

    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].name, "pg_table");
}
