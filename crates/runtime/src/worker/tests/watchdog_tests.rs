use super::*;
use crate::RuntimeRequestId;

fn list(request: u64) -> RuntimeCommand {
    RuntimeCommand::ListConnections {
        request_id: RuntimeRequestId(request),
    }
}

#[test]
fn a_command_is_named_without_its_fields() {
    assert_eq!(command_name(&list(7)), "ListConnections");
}

#[tokio::test]
async fn a_stuck_command_is_reported_abandoned_and_later_ones_are_kept() {
    let (command_tx, mut command_rx) = mpsc::channel(8);
    let (event_tx, mut event_rx) = mpsc::channel(8);
    let supervised = tokio::spawn(async move {
        let mut queued = VecDeque::new();
        let output = supervise(
            std::future::pending::<()>(),
            "ExecuteDdl",
            &mut command_rx,
            &mut queued,
            &event_tx,
            Duration::from_millis(10),
        )
        .await;
        (output, queued)
    });
    command_tx.send(list(1)).await.expect("open");

    assert!(matches!(
        event_rx.recv().await,
        Some(RuntimeEvent::WorkerStalled { .. })
    ));
    let abandon = RuntimeCommand::AbandonStalledCommand {
        request_id: RuntimeRequestId(2),
    };
    command_tx.send(abandon).await.expect("open");

    let (output, queued) = supervised.await.expect("joins");
    assert!(output.is_none());
    assert_eq!(queued.len(), 1);
    assert!(matches!(
        event_rx.recv().await,
        Some(RuntimeEvent::WorkerRecovered { abandoned: true, .. })
    ));
}

#[tokio::test]
async fn a_quick_command_says_nothing() {
    let (_command_tx, mut command_rx) = mpsc::channel(1);
    let (event_tx, mut event_rx) = mpsc::channel(1);
    let output = supervise(
        async { 5 },
        "ListConnections",
        &mut command_rx,
        &mut VecDeque::new(),
        &event_tx,
        STALLED_AFTER,
    )
    .await;
    assert_eq!(output, Some(5));
    assert!(event_rx.try_recv().is_err());
}
