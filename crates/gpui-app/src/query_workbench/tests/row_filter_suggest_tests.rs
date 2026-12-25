//! Tests for `../row_filter_suggest.rs`.
use super::*;
use db_pro_core::domain::connection::DriverType;

fn schema() -> FilterSchema {
    let column = |name: &str, data_type: &str, labels: &[&str]| FilterColumn {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        enum_labels: labels.iter().map(|label| (*label).to_owned()).collect(),
    };
    FilterSchema {
        driver: DriverType::Postgres,
        columns: vec![
            column("id", "bigint", &[]),
            column("status", "order_status", &["pending", "paid"]),
            column("is_priority", "boolean", &[]),
            column("created_at", "timestamp with time zone", &[]),
            column("customer_id", "bigint", &[]),
            column("updated_at", "timestamp with time zone", &[]),
        ],
    }
}

/// `|` marks the caret.
fn suggested(text: &str) -> Vec<String> {
    let caret = text.find('|').expect("a caret");
    suggest_where(&schema(), &text.replacen('|', "", 1), caret)
        .into_iter()
        .map(|suggestion| suggestion.text)
        .collect()
}

#[test]
fn one_matching_column_offers_its_own_comparisons() {
    let found = suggested("id = 1 AND stat|");
    assert_eq!(found[0], "status");
    assert!(found.contains(&"status = 'paid'".to_owned()));
    assert!(found.contains(&"status IN ('pending', 'paid')".to_owned()));
    assert!(found.contains(&"status IS NULL".to_owned()));
}

#[test]
fn an_empty_box_lists_the_columns_and_a_prefix_outranks_a_substring() {
    assert_eq!(
        suggested("|"),
        ["id", "status", "is_priority", "created_at", "customer_id", "updated_at"]
    );
    let found = suggested("c|");
    assert_eq!(found[0], "created_at");
    assert!(found.contains(&"customer_id".to_owned()));
}

#[test]
fn what_follows_depends_on_what_was_typed() {
    assert_eq!(suggested("status = |"), ["'pending'", "'paid'"]);
    assert_eq!(suggested("status = 'pa|"), ["'paid'"]);
    assert_eq!(suggested("status IN ('paid', |"), ["'pending'", "'paid'"]);
    assert_eq!(suggested("is_priority = t|"), ["true"]);
    assert_eq!(suggested("status = 'paid' |"), ["AND", "OR"]);
    assert_eq!(suggested("id > 1 a|"), ["AND"]);
    assert_eq!(suggested("status is|"), ["IS NULL", "IS NOT NULL"]);
    assert_eq!(suggested("(status = 'paid') o|"), ["OR"]);
    assert_eq!(suggested("id BETWEEN 1 AND |"), Vec::<String>::new());
    assert!(suggested("id BETWEEN 1 AND 2 AND |").contains(&"status".to_owned()));
}

#[test]
fn a_suggestion_replaces_the_word_under_the_caret_only() {
    let found = suggest_where(&schema(), "id = 1 AND stXX OR id = 2", 13);
    let status = found.iter().find(|item| item.text == "status").expect("status");
    assert_eq!(status.replace, 11..15);
}

#[test]
fn accepted_templates_leave_the_caret_inside_the_quotes() {
    let found = suggest_where(&schema(), "created_at", 10);
    let template = found
        .iter()
        .find(|item| item.text == "created_at >= ''")
        .expect("a date template");
    assert_eq!(template.caret_back, 1);
}

#[test]
fn a_caret_inside_a_character_suggests_nothing() {
    assert!(suggest_where(&schema(), "é", 1).is_empty());
}

#[test]
fn order_by_offers_unused_columns_then_a_direction() {
    let texts = |text: &str| {
        suggest_order(&schema(), text, text.len())
            .into_iter()
            .map(|suggestion| suggestion.text)
            .collect::<Vec<_>>()
    };
    assert_eq!(texts("id DESC, i"), ["is_priority", "customer_id"]);
    assert_eq!(texts("id "), ["ASC", "DESC"]);
    assert_eq!(texts("id d"), ["DESC"]);
    assert!(texts("id ASC ").is_empty());
}
