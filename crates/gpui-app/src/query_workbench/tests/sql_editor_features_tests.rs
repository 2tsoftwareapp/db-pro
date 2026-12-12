use db_pro_protocol::{UiSchemaColumn, UiSchemaSummary, UiTableSummary, UiViewSummary};

use super::{
    decode_component, encode_component, identifier_at_offset, resolve_table_target, table_hover_markdown,
    table_target_from_uri, table_target_uri, TableTarget,
};

fn catalog() -> UiSchemaSummary {
    UiSchemaSummary {
        table_details: vec![UiTableSummary {
            schema: "public".to_owned(),
            name: "orders".to_owned(),
            row_count: None,
            columns: (0..27)
                .map(|index| UiSchemaColumn {
                    name: format!("column_{index}"),
                    data_type: "integer".to_owned(),
                    nullable: index != 0,
                    is_primary_key: index == 0,
                })
                .collect(),
            foreign_keys: Vec::new(),
        }],
        views: vec![UiViewSummary {
            schema: "public".to_owned(),
            name: "recent_orders".to_owned(),
            definition: String::new(),
        }],
        ..UiSchemaSummary::default()
    }
}

#[test]
fn identifier_at_offset_returns_identifier_at_cursor_and_unicode_offsets() {
    let source = "SELECT 東京 FROM orders";
    assert_eq!(identifier_at_offset(source, 8), Some((7, 13, "東京".to_owned())));
    // A caret right after a word still targets it (F3 / Ctrl+click at word end).
    assert_eq!(identifier_at_offset(source, 13), Some((7, 13, "東京".to_owned())));
    assert_eq!(identifier_at_offset("SELECT  1", 7), None);
}

#[test]
fn table_resolution_supports_qualified_names_and_existing_alias_extraction() {
    let schema = catalog();
    let sql = "SELECT o.id FROM public.orders AS o";
    let alias_offset = sql.find("orders AS").unwrap() + 1;
    let target = resolve_table_target(sql, alias_offset, None, &schema).unwrap();
    assert_eq!(
        target,
        TableTarget {
            schema: "public".to_owned(),
            name: "orders".to_owned()
        }
    );

    let alias_sql = "SELECT o.id FROM public.orders AS o";
    let alias_offset = alias_sql.rfind("o").unwrap();
    assert_eq!(
        resolve_table_target(alias_sql, alias_offset, None, &schema),
        Some(TableTarget {
            schema: "public".to_owned(),
            name: "orders".to_owned()
        })
    );
}

#[test]
fn hover_contains_kind_columns_and_truncation_count() {
    let schema = catalog();
    let markdown = table_hover_markdown(
        &schema,
        &TableTarget {
            schema: "public".to_owned(),
            name: "orders".to_owned(),
        },
    )
    .unwrap();
    assert!(markdown.starts_with("**Table**"));
    assert!(markdown.contains("PK, NOT NULL"));
    assert!(markdown.contains("…2 more"));
    assert_eq!(markdown.matches("| `column_").count(), 25);
}

#[test]
fn hover_for_view_shows_kind_and_name_without_unavailable_columns() {
    let sql = "SELECT * FROM recent_orders";
    let schema = catalog();
    let target = resolve_table_target(sql, sql.find("recent_orders").unwrap() + 1, None, &schema).unwrap();
    let markdown = table_hover_markdown(&schema, &target).unwrap();
    assert_eq!(markdown, "**View**\n\n`public.recent_orders`");
}

#[test]
fn unknown_identifiers_do_not_resolve_to_tables() {
    let source = "SELECT missing_table";
    assert_eq!(
        resolve_table_target(source, source.find("missing_table").unwrap() + 1, None, &catalog()),
        None
    );
}

#[test]
fn table_definition_uri_round_trips_arbitrary_identifiers() {
    let target = TableTarget {
        schema: "odd/schema".to_owned(),
        name: "table name".to_owned(),
    };
    assert_eq!(table_target_from_uri(&table_target_uri(&target)), Some(target));
    assert_eq!(decode_component(&encode_component("orders")), Some("orders".to_owned()));
}
