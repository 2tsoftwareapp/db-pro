use db_pro_protocol::{UiSchemaColumn, UiSchemaIndex, UiViewSummary};

use super::*;

fn columns(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// The first column is the primary key.
fn table(schema: &str, name: &str, column_names: &[&str], foreign_keys: Vec<UiSchemaForeignKey>) -> UiTableSummary {
    UiTableSummary {
        schema: schema.to_owned(),
        name: name.to_owned(),
        row_count: None,
        columns: column_names
            .iter()
            .enumerate()
            .map(|(index, name)| UiSchemaColumn {
                name: (*name).to_owned(),
                data_type: "bigint".to_owned(),
                nullable: false,
                is_primary_key: index == 0,
            })
            .collect(),
        foreign_keys,
    }
}

fn key(name: &str, from: &[&str], (schema, table): (&str, &str), to: &[&str]) -> UiSchemaForeignKey {
    UiSchemaForeignKey {
        name: name.to_owned(),
        from_columns: columns(from),
        to_schema: schema.to_owned(),
        to_table: table.to_owned(),
        to_columns: columns(to),
        on_update: String::new(),
        on_delete: String::new(),
    }
}

fn index(table: &str, name: &str, on: &[&str], primary: bool, definition: &str) -> UiSchemaIndex {
    UiSchemaIndex {
        schema: "public".to_owned(),
        table_name: table.to_owned(),
        name: name.to_owned(),
        columns: columns(on),
        unique: true,
        primary,
        definition: definition.to_owned(),
        ..Default::default()
    }
}

fn shop() -> UiSchemaSummary {
    let order = ("public", "orders");
    UiSchemaSummary {
        table_details: vec![
            table("crm", "customers", &["id"], vec![]),
            table(
                "public",
                "orders",
                &["id", "customer_id", "parent_id"],
                vec![
                    key("fk_customer", &["customer_id"], ("crm", "customers"), &["id"]),
                    key("fk_parent", &["parent_id"], order, &["id"]),
                ],
            ),
            table(
                "public",
                "items",
                &["id", "order_id"],
                vec![key("fk_order", &["order_id"], order, &["id"])],
            ),
            table(
                "public",
                "invoices",
                &["order_id"],
                vec![key("fk_invoice", &["order_id"], order, &["id"])],
            ),
        ],
        indexes: vec![index("orders", "pk_orders", &["id"], true, "")],
        views: vec![UiViewSummary {
            schema: "public".to_owned(),
            name: "recent".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn lines(relations: &[Relation]) -> Vec<(&str, &str)> {
    relations
        .iter()
        .map(|relation| (relation.mapping.as_str(), relation.cardinality))
        .collect()
}

#[test]
fn keys_are_listed_in_both_directions() {
    let summary = object_summary(&shop(), "PostgreSQL", ("public", "orders")).unwrap();
    assert_eq!(summary.primary_key.as_deref(), Some("pk_orders (id)"));
    assert_eq!(
        lines(&summary.foreign_keys),
        [
            ("customer_id → crm.customers.id", "N:1"),
            ("parent_id → orders.id", "N:1")
        ]
    );
    assert_eq!(
        lines(&summary.referenced_by),
        [
            ("orders.parent_id → id", "1:N"),
            ("items.order_id → id", "1:N"),
            ("invoices.order_id → id", "1:1"),
        ]
    );
    assert_eq!(summary.foreign_keys[0].name.as_deref(), Some("fk_customer"));
    assert_eq!(
        summary.foreign_keys[0].table,
        ("crm".to_owned(), "customers".to_owned())
    );
    assert_eq!(summary.referenced_by[1].table.1, "items");
}

#[test]
fn only_a_full_unique_index_makes_a_key_one_to_one() {
    let cardinality = |definition: &str| {
        let mut shop = shop();
        shop.indexes
            .push(index("items", "items_order", &["order_id"], false, definition));
        object_summary(&shop, "PostgreSQL", ("public", "items"))
            .unwrap()
            .foreign_keys[0]
            .cardinality
    };
    assert_eq!(
        cardinality("CREATE UNIQUE INDEX items_order ON items (order_id)"),
        "1:1"
    );
    assert_eq!(cardinality(""), "1:1");
    let partial = "CREATE UNIQUE INDEX items_order ON items (order_id) WHERE active";
    assert_eq!(cardinality(partial), "N:1");
    let expression = "CREATE UNIQUE INDEX items_order ON items (order_id, lower(sku))";
    assert_eq!(cardinality(expression), "N:1");
    // An INCLUDE or WITH clause sits outside the key-column list and must not be mistaken for
    // an expression index.
    let with_include = "CREATE UNIQUE INDEX items_order ON items (order_id) INCLUDE (sku)";
    assert_eq!(cardinality(with_include), "1:1");
    let with_storage_params = "CREATE UNIQUE INDEX items_order ON items (order_id) WITH (fillfactor = 70)";
    assert_eq!(cardinality(with_storage_params), "1:1");
    // A quoted identifier or a line comment that happens to spell "where" is not the keyword.
    let quoted_identifier = r#"CREATE UNIQUE INDEX items_order ON items (order_id, "where")"#;
    assert_eq!(cardinality(quoted_identifier), "1:1");
    let commented = "CREATE UNIQUE INDEX items_order ON items (order_id) -- applies where needed";
    assert_eq!(cardinality(commented), "1:1");
}

#[test]
fn a_non_ascii_table_name_before_the_key_columns_does_not_panic() {
    let mut shop = shop();
    shop.indexes.push(index(
        "items",
        "items_order",
        &["order_id"],
        false,
        "CREATE UNIQUE INDEX items_order ON \"itëms\" (order_id)",
    ));
    assert_eq!(
        object_summary(&shop, "PostgreSQL", ("public", "items"))
            .unwrap()
            .foreign_keys[0]
            .cardinality,
        "1:1"
    );
}

#[test]
fn a_comment_only_eats_its_own_line_and_a_newline_before_on_is_still_recognized() {
    let cardinality = |definition: &str| {
        let mut shop = shop();
        shop.indexes
            .push(index("items", "items_order", &["order_id"], false, definition));
        object_summary(&shop, "PostgreSQL", ("public", "items"))
            .unwrap()
            .foreign_keys[0]
            .cardinality
    };
    // A `--` comment on its own line must not swallow the key-column list that follows it.
    let commented_then_columns = "CREATE UNIQUE INDEX items_order -- note\nON items (order_id)";
    assert_eq!(cardinality(commented_then_columns), "1:1");
    // A newline (not just a space) around ON must still be matched, and a WHERE clause that
    // follows must still be seen (not silently skipped by a None short-circuit to "plain").
    let newline_on_partial = "CREATE UNIQUE INDEX items_order\nON items\n(order_id)\nWHERE active";
    assert_eq!(cardinality(newline_on_partial), "N:1");
}

#[test]
fn composite_keys_keep_their_columns_together() {
    let mut shop = shop();
    shop.table_details.push(table(
        "public",
        "parts",
        &["id"],
        vec![key("", &["a", "b"], ("public", "orders"), &["x", "y"])],
    ));
    let summary = object_summary(&shop, "PostgreSQL", ("public", "parts")).unwrap();
    assert_eq!(summary.foreign_keys[0].mapping, "(a, b) → orders (x, y)");
    assert_eq!(summary.foreign_keys[0].name, None);
}

#[test]
fn made_up_sqlite_names_are_left_out() {
    let mut shop = shop();
    shop.indexes.clear();
    let summary = object_summary(&shop, "SQLite", ("public", "orders")).unwrap();
    assert_eq!(summary.primary_key.as_deref(), Some("(id)"));
    assert!(summary.foreign_keys.iter().all(|relation| relation.name.is_none()));
}

#[test]
fn views_and_unknown_objects_are_told_apart() {
    let shop = shop();
    let view = object_summary(&shop, "PostgreSQL", ("public", "recent")).unwrap();
    assert!(!view.is_table);
    assert_eq!(object_summary(&shop, "PostgreSQL", ("public", "gone")), None);
}

#[test]
fn an_unquoted_non_ascii_table_name_is_sliced_on_character_boundaries() {
    assert!(covers_plain_columns(
        "CREATE UNIQUE INDEX items_order ON itëms (order_id)"
    ));
    assert!(!covers_plain_columns(
        "CREATE UNIQUE INDEX items_order ON itëms (lower(order_id))"
    ));
}

#[test]
fn a_predicate_written_without_a_space_is_still_partial() {
    assert!(!covers_plain_columns(
        "CREATE UNIQUE INDEX i ON items (order_id) WHERE(active)"
    ));
}

#[test]
fn backticked_names_and_block_comments_are_not_read_as_sql() {
    for definition in [
        "CREATE UNIQUE INDEX `where` ON items (order_id)",
        "CREATE UNIQUE INDEX i ON items (`a(b)`)",
        "CREATE UNIQUE INDEX i ON items (order_id) /* where (lower) */",
        "CREATE UNIQUE INDEX i ON items /* (old) */ (order_id)",
    ] {
        assert!(covers_plain_columns(definition), "{definition}");
    }
    assert!(!covers_plain_columns(
        "CREATE UNIQUE INDEX i ON items (order_id) /* note */ WHERE active"
    ));
}
