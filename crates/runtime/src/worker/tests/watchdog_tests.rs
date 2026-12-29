use std::collections::HashMap;
use std::sync::Mutex;

use tokio::sync::oneshot;

use super::*;
use crate::RuntimeRequestId;

fn list(request: u64) -> RuntimeCommand {
    RuntimeCommand::ListConnections {
        request_id: RuntimeRequestId(request),
    }
}

fn empty_cancels(event_tx: &mpsc::Sender<RuntimeEvent>) -> CancelHandles {
    CancelHandles {
        cancellations: Arc::new(Mutex::new(HashMap::new())),
        query_cancellations: Arc::new(Mutex::new(HashMap::new())),
        connection_test_cancellations: Arc::new(Mutex::new(HashMap::new())),
        event_tx: event_tx.clone(),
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
    let cancels = empty_cancels(&event_tx);
    let supervised = tokio::spawn(async move {
        let mut queued = VecDeque::new();
        let output = supervise(
            std::future::pending::<()>(),
            "ExecuteDdl",
            &mut command_rx,
            &mut queued,
            &event_tx,
            &cancels,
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
    let cancels = empty_cancels(&event_tx);
    let output = supervise(
        async { 5 },
        "ListConnections",
        &mut command_rx,
        &mut VecDeque::new(),
        &event_tx,
        &cancels,
        STALLED_AFTER,
    )
    .await;
    assert_eq!(output, Some(5));
    assert!(event_rx.try_recv().is_err());
}

#[tokio::test]
async fn abandon_before_stall_threshold_is_ignored() {
    let (command_tx, mut command_rx) = mpsc::channel(4);
    let (event_tx, mut event_rx) = mpsc::channel(4);
    let cancels = empty_cancels(&event_tx);
    let (done_tx, done_rx) = oneshot::channel();
    let supervised = tokio::spawn(async move {
        let mut queued = VecDeque::new();
        let output = supervise(
            async move { done_rx.await.expect("completes") },
            "ExecuteDdl",
            &mut command_rx,
            &mut queued,
            &event_tx,
            &cancels,
            STALLED_AFTER,
        )
        .await;
        (output, queued)
    });

    command_tx
        .send(RuntimeCommand::AbandonStalledCommand {
            request_id: RuntimeRequestId(1),
        })
        .await
        .expect("open");
    // Give `supervise` a turn to drain and ignore the early abandon.
    tokio::task::yield_now().await;
    done_tx.send(42).expect("still awaited");

    let (output, queued) = supervised.await.expect("joins");
    assert_eq!(output, Some(42));
    assert!(queued.is_empty());
    assert!(event_rx.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn full_event_channel_retries_stall_warning_without_blocking_work() {
    let (command_tx, mut command_rx) = mpsc::channel(4);
    let (event_tx, mut event_rx) = mpsc::channel(1);
    let cancels = empty_cancels(&event_tx);
    // Fill the single slot in `event_tx` so the first `try_send(WorkerStalled)` fails.
    event_tx
        .send(RuntimeEvent::WorkerRecovered {
            operation: "prior".to_owned(),
            abandoned: false,
        })
        .await
        .expect("fills channel");

    let supervised = tokio::spawn(async move {
        let mut queued = VecDeque::new();
        supervise(
            std::future::pending::<()>(),
            "ExecuteDdl",
            &mut command_rx,
            &mut queued,
            &event_tx,
            &cancels,
            Duration::from_millis(10),
        )
        .await
    });

    // Advance past the initial stall deadline while the event channel is still full.
    tokio::time::advance(Duration::from_millis(20)).await;
    tokio::task::yield_now().await;

    // Drain the blocking event, then advance past the 1 s retry interval.
    assert!(matches!(
        event_rx.recv().await,
        Some(RuntimeEvent::WorkerRecovered { .. })
    ));
    tokio::time::advance(Duration::from_secs(1)).await;

    assert!(matches!(
        event_rx.recv().await,
        Some(RuntimeEvent::WorkerStalled { operation }) if operation == "ExecuteDdl"
    ));

    command_tx
        .send(RuntimeCommand::AbandonStalledCommand {
            request_id: RuntimeRequestId(9),
        })
        .await
        .expect("open");
    assert!(supervised.await.expect("joins").is_none());
}

#[tokio::test]
async fn full_queue_rejects_excess_commands_and_keeps_abandon_and_cancels_working() {
    let (command_tx, mut command_rx) = mpsc::channel(2);
    let (event_tx, mut event_rx) = mpsc::channel(8);
    let cancels = empty_cancels(&event_tx);
    let (op_tx, op_rx) = oneshot::channel();
    cancels
        .cancellations
        .lock()
        .unwrap()
        .insert(RuntimeRequestId(50), op_tx);

    let supervised = tokio::spawn(async move {
        let mut queued = VecDeque::new();
        let output = supervise(
            std::future::pending::<()>(),
            "ExecuteDdl",
            &mut command_rx,
            &mut queued,
            &event_tx,
            &cancels,
            Duration::from_millis(10),
        )
        .await;
        (output, queued)
    });

    // Wait for the stall warning, then fill `queued` to its capacity (2) and send one excess command.
    assert!(matches!(
        event_rx.recv().await,
        Some(RuntimeEvent::WorkerStalled { .. })
    ));
    command_tx.send(list(1)).await.expect("fits in queued");
    command_tx.send(list(2)).await.expect("fits in queued");
    command_tx.send(list(3)).await.expect("excess command");

    assert!(matches!(
        event_rx.recv().await,
        Some(RuntimeEvent::Failed { request_id, .. }) if request_id == RuntimeRequestId(3)
    ));

    // Even with `queued` full, cancels and AbandonStalledCommand must still be handled.
    command_tx
        .send(RuntimeCommand::CancelOperation {
            request_id: RuntimeRequestId(50),
        })
        .await
        .expect("open");
    tokio::time::timeout(Duration::from_secs(2), op_rx)
        .await
        .expect("CancelOperation must still fire when queued is full")
        .expect("signal delivered");

    command_tx
        .send(RuntimeCommand::AbandonStalledCommand {
            request_id: RuntimeRequestId(99),
        })
        .await
        .expect("open");
    let (output, queued) = tokio::time::timeout(Duration::from_secs(2), supervised)
        .await
        .expect("AbandonStalledCommand must not be starved by a full queue")
        .expect("joins");
    assert!(output.is_none());
    assert_eq!(queued.len(), 2);
}

#[tokio::test]
async fn cancels_fire_immediately_during_a_stall_instead_of_queuing() {
    let (command_tx, mut command_rx) = mpsc::channel(4);
    let (event_tx, _event_rx) = mpsc::channel(4);
    let cancels = empty_cancels(&event_tx);

    let (op_tx, op_rx) = oneshot::channel();
    cancels
        .cancellations
        .lock()
        .unwrap()
        .insert(RuntimeRequestId(10), op_tx);
    let (test_tx, test_rx) = oneshot::channel();
    cancels
        .connection_test_cancellations
        .lock()
        .unwrap()
        .insert(RuntimeRequestId(11), test_tx);

    let (done_tx, done_rx) = oneshot::channel();
    let supervised = tokio::spawn(async move {
        let mut queued = VecDeque::new();
        let output = supervise(
            async move { done_rx.await.expect("completes") },
            "ExecuteDdl",
            &mut command_rx,
            &mut queued,
            &event_tx,
            &cancels,
            STALLED_AFTER,
        )
        .await;
        (output, queued)
    });

    command_tx
        .send(RuntimeCommand::CancelOperation {
            request_id: RuntimeRequestId(10),
        })
        .await
        .expect("open");
    command_tx
        .send(RuntimeCommand::CancelTestConnection {
            request_id: RuntimeRequestId(11),
        })
        .await
        .expect("open");

    tokio::time::timeout(Duration::from_secs(2), op_rx)
        .await
        .expect("CancelOperation must not wait behind stalled work")
        .expect("signal delivered");
    tokio::time::timeout(Duration::from_secs(2), test_rx)
        .await
        .expect("CancelTestConnection must not wait behind stalled work")
        .expect("signal delivered");

    done_tx.send(()).expect("completes");
    let (output, queued) = supervised.await.expect("joins");
    assert_eq!(output, Some(()));
    assert!(queued.is_empty());
}

#[tokio::test(start_paused = true)]
async fn queue_full_rejection_retries_when_event_channel_is_full() {
    let (command_tx, mut command_rx) = mpsc::channel(1);
    let (event_tx, mut event_rx) = mpsc::channel(1);
    let cancels = empty_cancels(&event_tx);
    // Fill the single event slot so the rejection's initial `try_send` returns `Full`.
    event_tx
        .send(RuntimeEvent::WorkerRecovered {
            operation: "prior".to_owned(),
            abandoned: false,
        })
        .await
        .expect("fills event channel");

    let (done_tx, done_rx) = oneshot::channel();
    let supervised = tokio::spawn(async move {
        let mut queued = VecDeque::new();
        let output = supervise(
            async move { done_rx.await.expect("completes") },
            "ExecuteDdl",
            &mut command_rx,
            &mut queued,
            &event_tx,
            &cancels,
            STALLED_AFTER,
        )
        .await;
        (output, queued)
    });

    // First command fills `queued` (capacity 1); second is rejected while `event_tx` is full.
    command_tx.send(list(1)).await.expect("fits in queued");
    command_tx.send(list(2)).await.expect("triggers rejection");
    tokio::task::yield_now().await;

    // Drain the blocking event and advance past the rejection retry interval.
    assert!(matches!(
        event_rx.recv().await,
        Some(RuntimeEvent::WorkerRecovered { .. })
    ));
    tokio::time::advance(REJECTION_RETRY_INTERVAL).await;

    assert!(matches!(
        event_rx.recv().await,
        Some(RuntimeEvent::Failed { request_id, .. }) if request_id == RuntimeRequestId(2)
    ));

    done_tx.send(()).expect("completes");
    let (output, queued) = supervised.await.expect("joins");
    assert_eq!(output, Some(()));
    assert_eq!(queued.len(), 1);
}
