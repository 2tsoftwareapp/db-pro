use super::*;

#[test]
fn a_restore_progress_event_that_ends_the_run_has_a_notice() {
    assert_eq!(restore_notice("completed"), Some("Database restored successfully."));
    assert_eq!(restore_notice("cancelled"), Some("Restore cancelled."));
    assert_eq!(restore_notice("running"), None);
}
