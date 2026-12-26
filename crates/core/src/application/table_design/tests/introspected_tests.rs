use super::*;
use crate::domain::schema::{CheckConstraint, Column, PrimaryKey, Table};

fn orders() -> IntrospectResult {
    let foreign_key = |from_table: &str, column: &str, to_table: &str| ForeignKey {
        name: format!("{from_table}_{to_table}"),
        from_table: from_table.into(),
        from_columns: vec![column.into()],
        to_table: to_table.into(),
        to_columns: vec!["id".into()],
        schema: "shop".into(),
        to_schema: "shop".into(),
        ..ForeignKey::default()
    };
    IntrospectResult {
        tables: vec![Table {
            name: "orders".into(),
            schema: "shop".into(),
            row_count: None,
        }],
        columns: ["id", "customer_id"]
            .into_iter()
            .enumerate()
            .map(|(ordinal, name)| Column {
                name: name.into(),
                ordinal,
                table_name: "orders".into(),
                schema: "shop".into(),
                ..Column::default()
            })
            .collect(),
        primary_keys: vec![PrimaryKey {
            constraint_name: "PRIMARY".into(),
            columns: vec!["id".into()],
            table_name: "orders".into(),
            schema: "shop".into(),
        }],
        indexes: vec![Index {
            name: "by_customer".into(),
            columns: vec!["customer_id".into()],
            method: "BTREE".into(),
            table_name: "orders".into(),
            schema: "shop".into(),
            ..Index::default()
        }],
        foreign_keys: vec![
            foreign_key("orders", "customer_id", "customers"),
            foreign_key("lines", "order_id", "orders"),
        ],
        check_constraints: vec![CheckConstraint {
            name: "positive".into(),
            table_name: "orders".into(),
            schema: "shop".into(),
            definition: "(id > 0)".into(),
        }],
        ..IntrospectResult::empty()
    }
}

#[test]
fn collects_the_parts_of_one_table() {
    let table = properties_from_introspection(&orders(), "shop", "orders").expect("table");
    assert_eq!(table.columns.len(), 2);
    assert_eq!(table.statistics.len(), 2);
    assert_eq!(table.constraints.len(), 2);
    assert_eq!(table.constraints[1].spec.expression, "id > 0");
    assert_eq!(table.indexes[0].spec.keys, "customer_id");
    assert!(table.foreign_keys[0].indexed);
    assert_eq!(table.foreign_keys[0].spec.on_delete, "NO ACTION");
    assert_eq!(table.inbound[0].table, "lines");
    assert!(table.access.is_none());
}

#[test]
fn an_unknown_table_is_an_error() {
    assert!(properties_from_introspection(&orders(), "shop", "missing").is_err());
}
