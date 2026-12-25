use super::super::table_data_edit::tests::fixture;
use super::*;
use db_pro_protocol::{UiColumn, UiTableForeignKey, UiTableSummary};

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn foreign_key(from: &[&str], to: &[&str]) -> UiTableForeignKey {
    UiTableForeignKey {
        name: "fk".to_owned(),
        from_columns: strings(from),
        to_schema: "crm".to_owned(),
        to_table: "customers".to_owned(),
        to_columns: strings(to),
        on_update: String::new(),
        on_delete: String::new(),
        match_option: String::new(),
        deferrable: false,
        initially_deferred: false,
    }
}

fn row_with_customer(customer: UiCell) -> (UiQueryResult, UiTableInfo) {
    let (mut result, mut info) = fixture();
    result.columns.push(UiColumn {
        name: "customer_id".to_owned(),
        data_type: "integer".to_owned(),
        nullable: true,
    });
    result.rows[0].push(customer);
    info.foreign_keys.push(foreign_key(&["customer_id"], &["id"]));
    (result, info)
}

#[test]
fn a_foreign_key_links_to_the_row_it_references() {
    let (result, info) = row_with_customer(UiCell::Number("8412".to_owned()));
    let links = row_links(&result, 0, &info, None);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].kind, LinkKind::References);
    assert_eq!(
        (links[0].schema.as_str(), links[0].table.as_str()),
        ("crm", "customers")
    );
    assert_eq!(links[0].value, "8412");
    assert_eq!(links[0].filter, "id = 8412");
}

#[test]
fn a_null_or_unknown_key_links_to_nothing() {
    let (result, info) = row_with_customer(UiCell::Null);
    assert!(row_links(&result, 0, &info, None).is_empty());
    assert!(row_links(&result, 9, &info, None).is_empty());
}

#[test]
fn composite_keys_quote_their_text_values() {
    let (result, mut info) = fixture();
    info.foreign_keys
        .push(foreign_key(&["id", "name"], &["id", "Full name"]));
    let mut result = result;
    result.rows[0][1] = UiCell::Text("O'Hara".to_owned());
    let links = row_links(&result, 0, &info, None);
    assert_eq!(links[0].filter, "id = 7 AND \"Full name\" = 'O''Hara'");
    assert_eq!(links[0].value, "7, O'Hara");
}

#[test]
fn tables_that_reference_this_one_are_listed_from_the_schema() {
    let (result, info) = fixture();
    let referencing = |to_table: &str| UiSchemaForeignKey {
        name: "fk".to_owned(),
        from_columns: strings(&["item_id"]),
        to_schema: "public".to_owned(),
        to_table: to_table.to_owned(),
        to_columns: strings(&["id"]),
        on_update: String::new(),
        on_delete: String::new(),
    };
    let summary = UiSchemaSummary {
        table_details: vec![UiTableSummary {
            schema: "public".to_owned(),
            name: "order_items".to_owned(),
            row_count: None,
            columns: Vec::new(),
            foreign_keys: vec![referencing("items"), referencing("other")],
        }],
        ..Default::default()
    };
    let links = row_links(&result, 0, &info, Some(&summary));
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].kind, LinkKind::ReferencedBy);
    assert_eq!(links[0].filter, "item_id = 7");
}

#[test]
fn a_referencing_table_is_named_once_even_with_two_keys() {
    let (_, info) = fixture();
    let key = |column: &str| UiSchemaForeignKey {
        name: column.to_owned(),
        from_columns: strings(&[column]),
        to_schema: "public".to_owned(),
        to_table: "items".to_owned(),
        to_columns: strings(&["id"]),
        on_update: String::new(),
        on_delete: String::new(),
    };
    let summary = UiSchemaSummary {
        table_details: vec![UiTableSummary {
            schema: "public".to_owned(),
            name: "swaps".to_owned(),
            row_count: None,
            columns: Vec::new(),
            foreign_keys: vec![key("old_item"), key("new_item")],
        }],
        ..Default::default()
    };
    assert_eq!(referencing_tables(&info, Some(&summary)), ["public.swaps"]);
    assert!(referencing_tables(&info, None).is_empty());
}
