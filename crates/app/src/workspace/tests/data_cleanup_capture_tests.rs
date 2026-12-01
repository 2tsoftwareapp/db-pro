use super::*;

fn app() -> DbProApp {
    let (bridge, _commands, _events) = TaskBridge::with_channels();
    DbProApp::with_task_bridge(bridge)
}

#[test]
fn transfer_capture_fixtures_cover_normal_running_error_and_success_without_provider_calls() {
    let mut app = app();
    assert!(app.open_data_cleanup_for_capture("transfers", true));
    assert_eq!(app.management.transfer.copy_columns, "id,name,email");
    assert_eq!(app.management.transfer.copy_key_columns, "id");
    assert!(app.management.transfer.transfer_jobs.is_empty());

    assert!(app.open_data_cleanup_for_capture("transfers-running", true));
    assert_eq!(app.management.transfer.transfer_jobs.len(), 1);
    let running = &app.management.transfer.transfer_jobs[0];
    assert_eq!(running.status, db_pro_core::domain::transfer::TransferStatus::Running);
    assert_eq!(running.progress.rows_read, 6_240);
    assert_eq!(running.progress.rows_written, 5_000);
    assert!(running.error.is_none());

    assert!(app.open_data_cleanup_for_capture("transfers-error", false));
    assert_eq!(app.management.transfer.transfer_jobs.len(), 1);
    let failed = &app.management.transfer.transfer_jobs[0];
    assert_eq!(failed.status, db_pro_core::domain::transfer::TransferStatus::Failed);
    assert!(failed
        .error
        .as_deref()
        .is_some_and(|error| error.contains("duplicate key")));

    assert!(app.open_data_cleanup_for_capture("transfers-success", true));
    assert_eq!(app.management.transfer.transfer_jobs.len(), 1);
    let succeeded = &app.management.transfer.transfer_jobs[0];
    assert_eq!(
        succeeded.status,
        db_pro_core::domain::transfer::TransferStatus::Succeeded
    );
    assert_eq!(succeeded.progress.rows_written, 12_480);
    assert!(succeeded.error.is_none());
}
