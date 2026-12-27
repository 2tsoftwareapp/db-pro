use db_pro_protocol::{UiQueryResult, UiStatementOutput};

use super::*;

fn statement(index: usize, rows: usize) -> UiStatementOutput {
    UiStatementOutput {
        statement_index: index,
        result_set: Some(UiQueryResult {
            columns: Vec::new(),
            rows: (0..rows).map(|_| vec![UiCell::Text("x".repeat(100))]).collect(),
            row_count: rows as u64,
            duration_ms: 0,
        }),
        affected_rows: None,
        duration_ms: 0,
        message: None,
        error: None,
    }
}

fn output(statements: Vec<UiStatementOutput>) -> UiQueryExecutionOutput {
    UiQueryExecutionOutput {
        statements,
        total_duration_ms: 0,
    }
}

fn row_counts(output: &UiQueryExecutionOutput) -> Vec<usize> {
    output
        .statements
        .iter()
        .filter_map(|statement| statement.result_set.as_ref())
        .map(|result| result.rows.len())
        .collect()
}

fn one_row_bytes() -> usize {
    row_bytes(&[UiCell::Text("x".repeat(100))])
}

#[test]
fn result_within_budget_is_left_alone() {
    let mut run = output(vec![statement(0, 10)]);

    assert_eq!(cap_rows(&mut run, one_row_bytes() * 10), None);
    assert_eq!(row_counts(&run), [10]);
}

#[test]
fn budget_is_shared_by_every_statement_of_the_run() {
    let mut run = output(vec![statement(0, 6), statement(1, 6), statement(2, 6)]);

    assert_eq!(cap_rows(&mut run, one_row_bytes() * 8), Some(8));
    assert_eq!(row_counts(&run), [6, 2, 0]);
}

#[test]
fn a_row_wider_than_the_budget_is_still_shown() {
    let mut run = output(vec![statement(0, 3)]);

    assert_eq!(cap_rows(&mut run, 1), Some(1));
    assert_eq!(row_counts(&run), [1]);
}
