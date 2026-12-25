use super::*;

fn column(name: &str, data_type: &str) -> UiTableColumn {
    UiTableColumn {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        ..Default::default()
    }
}

fn columns() -> Vec<UiTableColumn> {
    vec![
        UiTableColumn {
            is_identity: true,
            is_primary_key: true,
            ..column("id", "bigint")
        },
        column("total", "numeric"),
        UiTableColumn {
            nullable: true,
            ..column("note", "text")
        },
        UiTableColumn {
            nullable: true,
            ..column("details", "jsonb")
        },
    ]
}

fn rows(text: &str) -> Vec<InsertChange> {
    parse_batch(text, &columns()).unwrap()
}

fn problem(text: &str) -> String {
    parse_batch(text, &columns()).unwrap_err()
}

#[test]
fn every_object_becomes_a_row_with_only_the_columns_it_names() {
    let rows = rows(r#"[{"total": 5, "note": "first"}, {"total": 6}]"#);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].columns, ["total", "note"]);
    assert_eq!(rows[1].columns, ["total"]);
}

#[test]
fn long_numbers_keep_every_digit() {
    let rows = rows(r#"[{"total": 12345678901234567890.123456789}]"#);
    assert_eq!(
        rows[0].values,
        [UiCell::Number("12345678901234567890.123456789".to_owned())]
    );
}

#[test]
fn null_and_nested_json_are_values_of_their_columns() {
    let rows = rows(r#"[{"total": 1, "note": null, "details": {"a": [1, 2]}}]"#);
    assert_eq!(rows[0].values[1], UiCell::Null);
    assert_eq!(rows[0].columns[2], "details");
}

#[test]
fn a_problem_names_its_row_and_column() {
    assert_eq!(problem(r#"[{"total": 1}, {"note": "x"}]"#), "Row 2: total is required");
    assert_eq!(problem(r#"[{"total": null}]"#), "Row 1: total is NOT NULL");
    assert_eq!(
        problem(r#"[{"total": 1, "colour": 2}]"#),
        "Row 1: the table has no column colour"
    );
    assert!(problem(r#"[{"total": "many"}]"#).starts_with("Row 1: total: "));
    assert!(problem(r#"[{"total": [1]}]"#).contains("cannot hold an object or a list"));
}

#[test]
fn columns_the_database_fills_in_are_refused() {
    assert_eq!(
        problem(r#"[{"id": 1, "total": 1}]"#),
        "Row 1: id is filled in by the database; leave it out"
    );
}

#[test]
fn the_text_has_to_be_a_list_of_a_sensible_length() {
    assert_eq!(problem("[]"), "The list has no rows");
    assert!(problem(r#"{"total": 1}"#).starts_with("Expected a JSON array"));
    let too_many = vec![r#"{"total": 1}"#; MAX_BATCH_ROWS + 1].join(",");
    assert!(problem(&format!("[{too_many}]")).contains("the limit is 1000"));
}

#[test]
fn a_formatted_batch_follows_the_table_and_reads_back_the_same() {
    let text = r#"[{"note":"a \"b\"","total":10000000000000000000001}]"#;
    let formatted = format_batch(&json_rows(text).unwrap(), &columns());
    assert_eq!(
        formatted,
        "[\n  {\"total\": 10000000000000000000001, \"note\": \"a \\\"b\\\"\"}\n]"
    );
    assert_eq!(rows(&formatted), rows(text));
}

#[test]
fn the_example_shows_only_columns_to_fill_in() {
    assert_eq!(example_row(&columns()), "[{\"total\": …, \"note\": …, \"details\": …}]");
}
