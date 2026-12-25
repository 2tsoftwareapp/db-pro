use super::*;

fn column(data_type: &str) -> UiTableColumn {
    UiTableColumn {
        name: "value".to_owned(),
        data_type: data_type.to_owned(),
        ..Default::default()
    }
}

#[test]
fn only_columns_with_few_values_offer_a_list() {
    let mut status = column("order_status");
    status.enum_labels = vec!["paid".to_owned(), "shipped".to_owned()];
    assert_eq!(quick_values(&status), ["paid", "shipped"]);
    assert_eq!(quick_values(&column("BOOLEAN")), ["true", "false"]);
    assert!(quick_values(&column("text")).is_empty());
}

#[test]
fn keys_and_generated_columns_offer_nothing() {
    let mut key = column("boolean");
    key.is_primary_key = true;
    assert!(quick_values(&key).is_empty());
    let mut generated = column("boolean");
    generated.is_generated = true;
    assert!(quick_values(&generated).is_empty());
}

#[test]
fn json_is_shown_indented_and_broken_json_as_it_is() {
    assert!(json_text(&UiCell::Json("{\"a\":1}".to_owned())).unwrap().contains('\n'));
    assert_eq!(json_text(&UiCell::Json("{oops".to_owned())).unwrap(), "{oops");
    assert!(json_text(&UiCell::Text("{}".to_owned())).is_none());
}
