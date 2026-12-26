//! Evaluates a saved check's assertion against a `UiQueryResult`, producing exactly one of
//! Pass / Fail / Not Evaluated. A non-1-row result, a missing or NULL column, or a value that
//! does not match the declared type are all Not Evaluated — never Fail. Only a complete,
//! non-NULL, correctly-typed single value that fails the pass condition is Fail. A SQL error,
//! cancellation, or connection failure reported by the runtime is handled by the caller (it
//! never reaches a `UiQueryResult`) and is always Not Evaluated too.

use db_pro_protocol::{UiCell, UiQueryResult};

use super::model::Assertion;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckOutcomeKind {
    Pass,
    Fail,
    NotEvaluated,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CheckRunOutcome {
    pub(crate) kind: CheckOutcomeKind,
    pub(crate) reason: String,
    pub(crate) observed_text: Option<String>,
    pub(crate) elapsed_ms: u64,
}

fn cell_text(cell: &UiCell) -> Option<String> {
    match cell {
        UiCell::Null => None,
        UiCell::Boolean(value) => Some(value.to_string()),
        UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => Some(value.clone()),
    }
}

pub(crate) fn not_evaluated(reason: impl Into<String>, elapsed_ms: u64) -> CheckRunOutcome {
    CheckRunOutcome {
        kind: CheckOutcomeKind::NotEvaluated,
        reason: reason.into(),
        observed_text: None,
        elapsed_ms,
    }
}

pub(crate) fn evaluate(assertion: &Assertion, result: &UiQueryResult, elapsed_ms: u64) -> CheckRunOutcome {
    if result.rows.len() != 1 {
        return not_evaluated(
            format!(
                "Expected exactly 1 complete row, got {} — not a SQL execution error",
                result.rows.len()
            ),
            elapsed_ms,
        );
    }
    let expected_column = assertion.expected_column.trim();
    let Some(index) = result
        .columns
        .iter()
        .position(|column| column.name.eq_ignore_ascii_case(expected_column))
    else {
        return not_evaluated(
            format!("Column `{expected_column}` was not found in the result"),
            elapsed_ms,
        );
    };
    let row = &result.rows[0];
    let Some(cell) = row.get(index) else {
        return not_evaluated("Result row is shorter than its column list", elapsed_ms);
    };
    let Some(observed) = cell_text(cell) else {
        return not_evaluated(
            format!("Column `{expected_column}` is NULL — the assertion requires a non-NULL value"),
            elapsed_ms,
        );
    };
    if let Err(error) = assertion.required_type.parse(&observed) {
        return not_evaluated(
            format!("Column `{expected_column}` value `{observed}` does not match the declared type: {error}"),
            elapsed_ms,
        );
    }
    let expected_value = assertion.expected_value.trim();
    let Some(passed) = assertion
        .condition
        .evaluate(assertion.required_type, &observed, expected_value)
    else {
        return not_evaluated(
            "The pass condition cannot be evaluated for this declared type",
            elapsed_ms,
        );
    };
    CheckRunOutcome {
        kind: if passed {
            CheckOutcomeKind::Pass
        } else {
            CheckOutcomeKind::Fail
        },
        reason: format!(
            "{expected_column} = {observed} — {} {expected_value} ({})",
            assertion.condition.label(),
            if passed { "satisfied" } else { "not satisfied" }
        ),
        observed_text: Some(observed),
        elapsed_ms,
    }
}

#[cfg(test)]
#[path = "tests/evaluate_tests.rs"]
mod tests;
