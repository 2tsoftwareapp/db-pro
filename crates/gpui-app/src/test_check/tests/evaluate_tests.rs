use db_pro_protocol::{UiCell, UiColumn, UiQueryResult};

use super::*;
use crate::test_check::model::{Assertion, ParamType, PassCondition};

fn assertion() -> Assertion {
    Assertion {
        expected_column: "invalid_count".to_owned(),
        required_type: ParamType::Int64,
        condition: PassCondition::Equals,
        expected_value: "0".to_owned(),
    }
}

fn result_with(column: &str, rows: Vec<Vec<UiCell>>) -> UiQueryResult {
    UiQueryResult {
        columns: vec![UiColumn {
            name: column.to_owned(),
            data_type: "int8".to_owned(),
            nullable: true,
        }],
        rows,
        row_count: 1,
        duration_ms: 12,
    }
}

#[test]
fn passes_when_value_satisfies_condition() {
    let result = result_with("invalid_count", vec![vec![UiCell::Number("0".to_owned())]]);
    let outcome = evaluate(&assertion(), &result, 12);
    assert_eq!(outcome.kind, CheckOutcomeKind::Pass);
    assert_eq!(outcome.observed_text.as_deref(), Some("0"));
}

#[test]
fn fails_when_value_violates_condition_but_is_well_shaped() {
    let result = result_with("invalid_count", vec![vec![UiCell::Number("3".to_owned())]]);
    let outcome = evaluate(&assertion(), &result, 42);
    assert_eq!(outcome.kind, CheckOutcomeKind::Fail);
    assert_eq!(outcome.elapsed_ms, 42);
}

#[test]
fn not_evaluated_when_row_count_is_not_exactly_one() {
    let empty = result_with("invalid_count", vec![]);
    assert_eq!(evaluate(&assertion(), &empty, 0).kind, CheckOutcomeKind::NotEvaluated);

    let two_rows = result_with(
        "invalid_count",
        vec![
            vec![UiCell::Number("0".to_owned())],
            vec![UiCell::Number("1".to_owned())],
        ],
    );
    assert_eq!(
        evaluate(&assertion(), &two_rows, 0).kind,
        CheckOutcomeKind::NotEvaluated
    );
}

#[test]
fn not_evaluated_when_column_missing() {
    let result = result_with("other_column", vec![vec![UiCell::Number("0".to_owned())]]);
    assert_eq!(evaluate(&assertion(), &result, 0).kind, CheckOutcomeKind::NotEvaluated);
}

#[test]
fn not_evaluated_when_value_is_null() {
    let result = result_with("invalid_count", vec![vec![UiCell::Null]]);
    let outcome = evaluate(&assertion(), &result, 0);
    assert_eq!(outcome.kind, CheckOutcomeKind::NotEvaluated);
    assert!(outcome.reason.contains("NULL"));
}

#[test]
fn not_evaluated_when_declared_type_mismatches_observed_value() {
    let result = result_with("invalid_count", vec![vec![UiCell::Text("not-a-number".to_owned())]]);
    assert_eq!(evaluate(&assertion(), &result, 0).kind, CheckOutcomeKind::NotEvaluated);
}

#[test]
fn not_evaluated_helper_never_produces_pass_or_fail() {
    let outcome = not_evaluated("statement timed out", 5_000);
    assert_eq!(outcome.kind, CheckOutcomeKind::NotEvaluated);
    assert_eq!(outcome.elapsed_ms, 5_000);
    assert!(outcome.observed_text.is_none());
}
