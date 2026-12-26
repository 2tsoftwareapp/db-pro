use super::*;
use crate::domain::schema::{Index, IntrospectResult, RelationKind, View};

fn empty_introspect() -> IntrospectResult {
    IntrospectResult {
        schemas: Vec::new(),
        tables: Vec::new(),
        columns: Vec::new(),
        primary_keys: Vec::new(),
        indexes: Vec::new(),
        foreign_keys: Vec::new(),
        check_constraints: Vec::new(),
        views: Vec::new(),
        triggers: Vec::new(),
        functions: Vec::new(),
        sequences: Vec::new(),
        table_definition_sql: Vec::new(),
    }
}

#[test]
fn a_materialized_view_has_no_entry_in_tables_but_is_still_found() {
    let mut introspect = empty_introspect();
    introspect.views.push(View {
        name: "order_summary_mv".to_owned(),
        schema: "public".to_owned(),
        definition: "SELECT 1".to_owned(),
        kind: RelationKind::MaterializedView,
    });
    introspect.indexes.push(Index {
        name: "order_summary_mv_id_idx".to_owned(),
        columns: vec!["id".to_owned()],
        unique: true,
        method: "btree".to_owned(),
        primary: false,
        include_columns: Vec::new(),
        predicate: None,
        definition: "CREATE UNIQUE INDEX ...".to_owned(),
        origin: Default::default(),
        table_name: "order_summary_mv".to_owned(),
        schema: "public".to_owned(),
    });

    let info = build_table_info(introspect, "public", "order_summary_mv").expect("materialized view is found");

    assert_eq!(info.table.name, "order_summary_mv");
    assert_eq!(info.indexes.len(), 1);
    assert!(info.indexes[0].unique);
}

#[test]
fn an_unknown_relation_is_still_reported_as_not_found() {
    let introspect = empty_introspect();

    let error = build_table_info(introspect, "public", "missing").unwrap_err();

    assert!(matches!(error, DbError::NotFound(_)));
}
