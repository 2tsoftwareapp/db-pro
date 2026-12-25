use super::*;

fn column(name: &str, data_type: &str) -> UiTableColumn {
    UiTableColumn {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        ..Default::default()
    }
}

#[test]
fn a_new_row_starts_with_the_default_then_null_then_a_value() {
    let required = column("name", "text");
    let nullable = UiTableColumn {
        nullable: true,
        ..required.clone()
    };
    let with_default = UiTableColumn {
        default: Some("'new'".to_owned()),
        ..nullable.clone()
    };
    assert_eq!(first_mode(&required, false), FieldMode::Value);
    assert_eq!(first_mode(&nullable, false), FieldMode::Null);
    assert_eq!(first_mode(&with_default, false), FieldMode::Default);
}

#[test]
fn an_update_leaves_every_column_alone_until_it_is_chosen() {
    let with_default = UiTableColumn {
        nullable: true,
        default: Some("1".to_owned()),
        ..column("total", "integer")
    };
    assert_eq!(first_mode(&with_default, true), FieldMode::Keep);
    assert_eq!(
        field_modes(&with_default, true),
        [FieldMode::Keep, FieldMode::Value, FieldMode::Null]
    );
}

#[test]
fn only_modes_the_column_can_take_are_offered() {
    assert_eq!(field_modes(&column("name", "text"), false), [FieldMode::Value]);
    assert_eq!(
        field_modes(&column("name", "text"), true),
        [FieldMode::Keep, FieldMode::Value]
    );
}

#[test]
fn typed_text_has_to_fit_the_column() {
    let total = column("total", "integer");
    assert_eq!(parse_column_value("12", &total), Ok(UiCell::Number("12".to_owned())));
    assert!(parse_column_value("twelve", &total).is_err());

    let status = UiTableColumn {
        enum_labels: vec!["paid".to_owned(), "open".to_owned()],
        ..column("status", "order_status")
    };
    assert!(parse_column_value(" paid ", &status).is_ok());
    assert!(parse_column_value("lost", &status).is_err());
}

#[test]
fn a_forgotten_field_is_called_that() {
    assert_eq!(
        value_problem("total", " ", "integer cannot be empty"),
        "total needs a value"
    );
    assert_eq!(value_problem("total", "x", "not a number"), "total: not a number");
}
