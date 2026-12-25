use super::*;

#[test]
fn an_empty_field_says_what_it_would_store() {
    let text = UiTableColumn {
        data_type: "text".to_owned(),
        ..Default::default()
    };
    let total = UiTableColumn {
        data_type: "integer".to_owned(),
        ..Default::default()
    };
    let nullable = UiTableColumn {
        nullable: true,
        ..total.clone()
    };
    let numbered = UiTableColumn {
        default: Some("0".to_owned()),
        ..nullable.clone()
    };
    assert_eq!(column_hint(&text), "Empty text");
    assert_eq!(column_hint(&total), "Required");
    assert_eq!(column_hint(&nullable), "NULL");
    assert_eq!(column_hint(&numbered), "0");
}
