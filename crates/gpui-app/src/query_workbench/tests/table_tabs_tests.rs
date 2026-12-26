use super::*;

fn key(schema: &str, table: &str) -> TableTabKey {
    (schema.to_owned(), table.to_owned())
}

#[test]
fn labels_use_the_table_name_and_qualify_only_clashing_tabs() {
    let order = [key("main", "orders"), key("main", "customers")];
    assert_eq!(table_tab_labels(&order), vec!["orders", "customers"]);

    let clashing = [
        key("public", "orders"),
        key("archive", "orders"),
        key("public", "users"),
    ];
    assert_eq!(
        table_tab_labels(&clashing),
        vec!["public.orders", "archive.orders", "users"]
    );
    assert!(table_tab_labels(&[]).is_empty());
}

#[test]
fn only_preview_events_carry_a_routable_request_id() {
    let id = RequestId(7);
    assert_eq!(
        table_event_request_id(&UiEvent::QueryFailed {
            request_id: id,
            message: "boom".into()
        }),
        Some(id)
    );
    assert_eq!(
        table_event_request_id(&UiEvent::TableDdlLoaded {
            request_id: id,
            ddl: db_pro_core::domain::schema::RelationDdl {
                sql: "CREATE TABLE t (id INT);".into(),
                source: db_pro_core::domain::schema::DdlSource::Stored,
            },
        }),
        Some(id)
    );
    assert_eq!(
        table_event_request_id(&UiEvent::OperationCompleted {
            request_id: id,
            operation: "table-changes.applied".into()
        }),
        None
    );
}
