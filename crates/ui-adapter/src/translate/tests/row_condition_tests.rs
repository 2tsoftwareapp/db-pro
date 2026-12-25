//! Tests for `../row_condition.rs`.
use super::*;

fn column(name: &str, data_type: &str) -> UiConditionColumn {
    UiConditionColumn {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
    }
}

fn compared_value(data_type: &str, value: &str) -> CellValue {
    match map_row_condition(UiRowCondition::Compare {
        column: column("c", data_type),
        operator: UiCompareOperator::GreaterThanOrEqual,
        value: value.to_owned(),
    }) {
        RowCondition::Compare { op, value, .. } => {
            assert_eq!(op, CompareOp::Gte);
            value
        }
        other => panic!("expected a comparison, got {other:?}"),
    }
}

#[test]
fn literals_take_the_type_of_their_column() {
    assert_eq!(compared_value("BIGINT", "100"), CellValue::Int64(100));
    assert_eq!(compared_value("integer", "1.5"), CellValue::Decimal("1.5".to_owned()));
    assert_eq!(
        compared_value("NUMERIC(20,4)", "1234567890123456.1234"),
        CellValue::Decimal("1234567890123456.1234".to_owned())
    );
    assert_eq!(compared_value("boolean", "true"), CellValue::Bool(true));
    assert_eq!(
        compared_value("order_status", "paid"),
        CellValue::Text("paid".to_owned())
    );
    assert_eq!(compared_value("interval", "5"), CellValue::Text("5".to_owned()));
}

#[test]
fn groups_and_lists_keep_their_shape() {
    let mapped = map_row_condition(UiRowCondition::Any(vec![
        UiRowCondition::Not(Box::new(UiRowCondition::IsNull(column("a", "text")))),
        UiRowCondition::InList {
            column: column("b", "int"),
            values: vec!["1".to_owned(), "2".to_owned()],
        },
    ]));
    let RowCondition::Any(parts) = mapped else {
        panic!("expected OR");
    };
    assert!(matches!(&parts[0], RowCondition::Not(inner) if matches!(**inner, RowCondition::IsNull(_))));
    assert!(matches!(
        &parts[1],
        RowCondition::InList { values, .. } if values == &[CellValue::Int64(1), CellValue::Int64(2)]
    ));
}

#[test]
fn previewed_parameters_read_as_values_not_as_debug_output() {
    let preview = map_statement_preview(MutationStatementPreview {
        mutation_index: 3,
        sql: "UPDATE t SET a = $1".to_owned(),
        params: vec![
            QueryParam::Text("O'Brien".to_owned()),
            QueryParam::Null,
            QueryParam::Int64(7),
            QueryParam::Text("é".repeat(MAX_PREVIEW_PARAM_CHARS + 1)),
        ],
    });
    assert_eq!(preview.change_index, 3);
    assert_eq!(preview.params[..3], ["'O''Brien'", "NULL", "7"]);
    assert!(preview.params[3].ends_with("…'"));
}
