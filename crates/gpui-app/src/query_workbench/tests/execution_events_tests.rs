use std::time::Duration;

use db_pro_protocol::{RequestId, UiEvent, UiQueryError, UiQueryExecutionOutput, UiStatementOutput};

use super::{cancelled_message, execution_failure_report};

#[test]
fn a_cancelled_run_names_the_statement_it_stopped_in() {
    assert_eq!(
        cancelled_message(Some(2), Duration::from_millis(3_000)),
        "§2 cancelled after 3.0 s"
    );
    assert_eq!(
        cancelled_message(None, Duration::from_millis(3_000)),
        "Query cancelled after 3.0 s"
    );
}

/// A script's own transaction-level failure (e.g. the connection dropping
/// mid-`COMMIT`) has no per-statement error; the adapter appends it to
/// `statements` as a sentinel entry instead of a new output field.
#[test]
fn a_scripts_transaction_level_failure_is_found_among_its_statements() {
    let event = UiEvent::QueryMultiCompleted {
        request_id: RequestId(1),
        output: UiQueryExecutionOutput {
            statements: vec![
                UiStatementOutput {
                    statement_index: 0,
                    result_set: None,
                    affected_rows: Some(1),
                    duration_ms: 1,
                    message: None,
                    error: None,
                },
                UiStatementOutput {
                    statement_index: 1,
                    result_set: None,
                    affected_rows: None,
                    duration_ms: 0,
                    message: None,
                    error: Some(UiQueryError {
                        code: "DB_CONNECTION_LOST_IN_FLIGHT".to_owned(),
                        message: "connection closed while a commit was in flight".to_owned(),
                        position: None,
                        detail: None,
                        hint: None,
                        sqlstate: None,
                    }),
                },
            ],
            total_duration_ms: 1,
        },
    };
    let report = execution_failure_report(&event).expect("the sentinel statement's error is found");
    assert_eq!(report.code, "DB_CONNECTION_LOST_IN_FLIGHT");
}
