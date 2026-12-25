use super::*;

#[tokio::test]
async fn a_run_is_visible_only_inside_its_scope() {
    let run = QueryRun::new(QuerySource::Agent);
    let seen = with_query_run(run, async { active_query_run().map(|run| run.source()) }).await;
    assert_eq!(seen, Some(QuerySource::Agent));
    assert!(active_query_run().is_none());
}

#[tokio::test]
async fn a_cancel_request_reaches_the_running_task() {
    let run = QueryRun::new(QuerySource::Editor);
    let canceller = run.clone();
    let seen = with_query_run(run, async {
        canceller.request_cancel();
        active_query_run().is_some_and(|run| run.is_cancel_requested())
    })
    .await;
    assert!(seen);
}
