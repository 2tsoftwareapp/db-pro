use std::time::Duration;

use super::cancelled_message;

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
