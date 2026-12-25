use std::sync::Mutex;

use super::*;

#[tokio::test]
async fn progress_reaches_the_observer_only_inside_its_scope() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    report_statement_started(9);
    with_query_progress(Arc::new(move |index| sink.lock().unwrap().push(index)), async {
        report_statement_started(0);
        report_statement_started(1);
    })
    .await;
    report_statement_started(9);
    assert_eq!(*seen.lock().unwrap(), vec![0, 1]);
    assert!(active_query_progress().is_none());
}
