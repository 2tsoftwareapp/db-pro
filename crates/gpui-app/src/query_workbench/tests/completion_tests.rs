use std::rc::Rc;

use db_pro_core::domain::connection::DriverType;
use db_pro_protocol::{UiSchemaColumn, UiSchemaForeignKey, UiSchemaSummary, UiTableSummary};

use super::{known_sql_names, SqlCompletionProvider};

fn sample_schema() -> Rc<UiSchemaSummary> {
    Rc::new(UiSchemaSummary {
        schemas: vec!["public".to_owned()],
        tables: vec!["users".to_owned(), "orders".to_owned()],
        columns: vec![
            "id".to_owned(),
            "email".to_owned(),
            "user_id".to_owned(),
            "total".to_owned(),
        ],
        table_details: vec![
            UiTableSummary {
                schema: "public".to_owned(),
                name: "users".to_owned(),
                row_count: Some(10),
                columns: vec![
                    UiSchemaColumn {
                        name: "id".to_owned(),
                        data_type: "bigint".to_owned(),
                        nullable: false,
                        is_primary_key: true,
                    },
                    UiSchemaColumn {
                        name: "email".to_owned(),
                        data_type: "text".to_owned(),
                        nullable: false,
                        is_primary_key: false,
                    },
                ],
                foreign_keys: Vec::new(),
            },
            UiTableSummary {
                schema: "public".to_owned(),
                name: "orders".to_owned(),
                row_count: Some(50),
                columns: vec![
                    UiSchemaColumn {
                        name: "id".to_owned(),
                        data_type: "bigint".to_owned(),
                        nullable: false,
                        is_primary_key: true,
                    },
                    UiSchemaColumn {
                        name: "user_id".to_owned(),
                        data_type: "bigint".to_owned(),
                        nullable: false,
                        is_primary_key: false,
                    },
                    UiSchemaColumn {
                        name: "total".to_owned(),
                        data_type: "numeric".to_owned(),
                        nullable: true,
                        is_primary_key: false,
                    },
                ],
                foreign_keys: vec![UiSchemaForeignKey {
                    name: "orders_user_id_fkey".to_owned(),
                    from_columns: vec!["user_id".to_owned()],
                    to_schema: "public".to_owned(),
                    to_table: "users".to_owned(),
                    to_columns: vec!["id".to_owned()],
                    on_update: String::new(),
                    on_delete: String::new(),
                }],
            },
        ],
        ..Default::default()
    })
}

#[test]
fn resolves_table_alias_dot_columns() {
    let provider = SqlCompletionProvider::default();
    provider.update(
        Some(DriverType::Postgres),
        Some(sample_schema()),
        Some("public".to_owned()),
    );
    let sql = "SELECT u. FROM public.users u";
    let cursor = "SELECT u.".len();
    let items = provider.complete(sql, cursor, true);
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert!(labels.contains(&"id"), "expected id in {labels:?}");
    assert!(labels.contains(&"email"), "expected email in {labels:?}");
}

#[test]
fn suggests_cte_names_and_columns() {
    let provider = SqlCompletionProvider::default();
    provider.update(
        Some(DriverType::Postgres),
        Some(sample_schema()),
        Some("public".to_owned()),
    );
    let sql = "WITH active_users AS (SELECT id, email FROM users) SELECT active_users. FROM ";
    let cursor_dot = "WITH active_users AS (SELECT id, email FROM users) SELECT active_users.".len();
    let dot_items = provider.complete(sql, cursor_dot, true);
    let dot_labels: Vec<&str> = dot_items.iter().map(|i| i.label.as_str()).collect();
    assert!(dot_labels.contains(&"email"), "expected CTE column in {dot_labels:?}");

    let from_items = provider.complete(sql, sql.len(), true);
    let from_labels: Vec<&str> = from_items.iter().map(|i| i.label.as_str()).collect();
    assert!(
        from_labels.contains(&"active_users"),
        "expected CTE name in {from_labels:?}"
    );
}

#[test]
fn suggests_fk_join_conditions_in_join_and_on_contexts() {
    let provider = SqlCompletionProvider::default();
    provider.update(
        Some(DriverType::Postgres),
        Some(sample_schema()),
        Some("public".to_owned()),
    );

    let join_sql = "SELECT * FROM users u JOIN ";
    let join_items = provider.complete(join_sql, join_sql.len(), true);
    assert!(
        join_items
            .iter()
            .any(|i| i.label.contains("orders ON orders.user_id = u.id")),
        "expected FK join target snippet in {:?}",
        join_items.iter().map(|i| &i.label).collect::<Vec<_>>()
    );

    let on_sql = "SELECT * FROM users u JOIN orders o ON ";
    let on_items = provider.complete(on_sql, on_sql.len(), true);
    assert!(
        on_items.iter().any(|i| i.label == "o.user_id = u.id"),
        "expected FK ON condition in {:?}",
        on_items.iter().map(|i| &i.label).collect::<Vec<_>>()
    );
}

#[test]
fn unclosed_cte_does_not_panic_and_infers_partial_columns() {
    let provider = SqlCompletionProvider::default();
    provider.update(
        Some(DriverType::Postgres),
        Some(sample_schema()),
        Some("public".to_owned()),
    );

    let bare = "WITH cte AS (";
    let bare_items = provider.complete(bare, bare.len(), true);
    assert!(!bare_items.is_empty());

    let partial = "WITH cte AS (SELECT id, name FROM users";
    let partial_items = provider.complete(partial, partial.len(), true);
    assert!(!partial_items.is_empty());
}

#[test]
fn hover_explains_a_called_function_but_not_a_string_or_a_column() {
    let provider = SqlCompletionProvider::default();
    provider.update(
        Some(DriverType::Postgres),
        Some(sample_schema()),
        Some("public".to_owned()),
    );
    let sql = "SELECT count(*), 'count(1)' FROM users";
    let call = provider.hover_at(sql, sql.find("count(*").expect("call") + 1);
    assert!(call.is_some_and(|text| text.contains("count(")), "a call is documented");
    assert_eq!(provider.hover_at(sql, sql.find("count(1").expect("text") + 1), None);
}

#[test]
fn function_docs_follow_the_engine() {
    let provider = SqlCompletionProvider::default();
    let sql = "SELECT date_trunc('day', now())";
    let offset = sql.find("date_trunc").expect("call") + 2;
    provider.update(Some(DriverType::Postgres), None, None);
    assert!(provider.hover_at(sql, offset).is_some());
    provider.update(Some(DriverType::SQLite), None, None);
    assert_eq!(provider.hover_at(sql, offset), None);
}

#[test]
fn names_known_for_a_fix_come_from_the_tables_of_the_statement() {
    let provider = SqlCompletionProvider::default();
    provider.update(
        Some(DriverType::Postgres),
        Some(sample_schema()),
        Some("public".to_owned()),
    );
    let known = known_sql_names(&provider, "SELECT emial FROM users");
    assert!(known.tables.iter().any(|name| name == "orders"));
    assert!(known.columns.iter().any(|name| name == "email"));
    assert!(!known.columns.iter().any(|name| name == "user_id"));
}
