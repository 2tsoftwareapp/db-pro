use super::*;
use db_pro_protocol::UiColumn;

#[test]
fn chart_uses_numeric_columns_and_keeps_repeated_labels_apart() {
    let result = UiQueryResult {
        columns: ["name", "total"]
            .map(|name| UiColumn {
                name: name.to_owned(),
                data_type: String::new(),
                nullable: true,
            })
            .to_vec(),
        rows: vec![
            vec![UiCell::Text("a".into()), UiCell::Number("2".into())],
            vec![UiCell::Text("a".into()), UiCell::Number("3".into())],
            vec![UiCell::Text("b".into()), UiCell::Null],
        ],
        row_count: 3,
        duration_ms: 0,
    };
    assert_eq!(numeric_columns(&result), [1]);
    assert_eq!(
        points(&result, 0, 1),
        [("a".to_owned(), 2.0), ("a (2)".to_owned(), 3.0)]
    );
}
