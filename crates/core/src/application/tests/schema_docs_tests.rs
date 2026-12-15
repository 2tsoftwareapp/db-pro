use super::*;
use crate::domain::schema::{Column, ForeignKey, Table};

fn col(name: &str, data_type: &str, table: &str, pk: bool) -> Column {
    Column {
        name: name.into(),
        data_type: data_type.into(),
        nullable: !pk,
        is_primary_key: pk,
        table_name: table.into(),
        schema: "public".into(),
        ..Default::default()
    }
}

fn schema_with_fk() -> IntrospectResult {
    let mut schema = IntrospectResult::empty();
    schema.tables = vec![
        Table {
            name: "orders".into(),
            schema: "public".into(),
            row_count: None,
        },
        Table {
            name: "order items".into(),
            schema: "public".into(),
            row_count: None,
        },
    ];
    schema.columns = vec![
        col("id", "int", "orders", true),
        col("id", "int", "order items", true),
        col("order-id", "int", "order items", false),
    ];
    schema.foreign_keys = vec![ForeignKey {
        name: "fk_items_order".into(),
        from_table: "order items".into(),
        from_columns: vec!["order-id".into()],
        to_table: "orders".into(),
        to_columns: vec!["id".into()],
        schema: "public".into(),
        to_schema: "public".into(),
        ..Default::default()
    }];
    schema
}

#[test]
fn mermaid_er_diagram_lists_entities_relationships_and_keys() {
    let diagram = export_schema_mermaid_er(&schema_with_fk());

    assert!(diagram.starts_with("erDiagram\n"));
    // Referenced table is the parent side of the crow's-foot edge.
    assert!(diagram.contains("public__orders ||--o{ public__order_items : \"fk_items_order\""));
    assert!(diagram.contains("public__orders {"));
    assert!(diagram.contains("int id PK"));
    // Non-identifier characters are folded so the diagram still parses.
    assert!(diagram.contains("int order_id FK"));
}

#[test]
fn mermaid_er_diagram_empty_schema_is_still_parseable() {
    assert_eq!(export_schema_mermaid_er(&IntrospectResult::empty()), "erDiagram\n");
}

#[test]
fn mermaid_er_diagram_sanitizes_leading_digits() {
    let mut schema = IntrospectResult::empty();
    schema.tables = vec![Table {
        name: "2fa".into(),
        schema: "public".into(),
        row_count: None,
    }];
    assert!(export_schema_mermaid_er(&schema).contains("public___2fa {"));
}
