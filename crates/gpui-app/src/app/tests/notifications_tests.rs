use super::*;

#[test]
fn feedback_log_bounds_at_fifty_entries_newest_first() {
    let mut log = FeedbackLog::default();
    for idx in 0..65 {
        log.record_with_timestamp(
            FeedbackLevel::Info,
            format!("Event {idx}"),
            format!("Detail {idx}"),
            "12:00:00",
        );
    }

    assert_eq!(log.entries().len(), MAX_FEEDBACK_ENTRIES);
    assert_eq!(log.unread_count(), MAX_FEEDBACK_ENTRIES);
    assert_eq!(log.latest().map(|entry| entry.title.as_str()), Some("Event 64"));
    assert_eq!(log.entries().back().map(|entry| entry.title.as_str()), Some("Event 15"));
}

#[test]
fn feedback_log_mark_read_and_clear_reset_unread_count() {
    let mut log = FeedbackLog::default();
    log.record_with_timestamp(FeedbackLevel::Success, "Connected", "dbpro", "10:00:00");
    log.record_with_timestamp(FeedbackLevel::Error, "Failed", "timeout", "10:00:05");
    assert_eq!(log.unread_count(), 2);

    log.mark_all_read();
    assert_eq!(log.unread_count(), 0);
    assert_eq!(log.entries().len(), 2);

    log.clear();
    assert_eq!(log.entries().len(), 0);
    assert!(log.latest().is_none());
}

#[test]
fn feedback_state_queues_toasts_and_marks_read_on_popover_open() {
    let mut state = FeedbackState::default();
    state.notify_success("Saved", "Connection saved");
    state.notify_warning("Conflict", "Row changed");

    assert_eq!(state.unread_count(), 2);
    assert_eq!(state.pending_toasts.len(), 2);

    state.set_popover_open(true);
    assert_eq!(state.unread_count(), 0);
}

#[test]
fn feedback_arriving_while_popover_is_open_is_read() {
    let mut state = FeedbackState::default();
    state.set_popover_open(true);
    state.notify_warning("Conflict", "Row changed");
    state.record_success("Saved", "Connection saved");

    assert_eq!(state.unread_count(), 0);
    assert_eq!(state.snapshot_entries().len(), 2);
    assert!(state.snapshot_entries().iter().all(|entry| !entry.unread));
}

#[test]
fn connection_outcomes_pop_a_toast_only_when_the_editor_is_closed() {
    let cases = [
        (FeedbackLevel::Success, "Connection test passed"),
        (FeedbackLevel::Error, "Connection test failed"),
        (FeedbackLevel::Error, "Could not save connection"),
    ];
    for editor_open in [true, false] {
        let mut state = FeedbackState::default();
        for (level, title) in cases {
            state.notify_connection_outcome(editor_open, level, title, "Detail");
            let entry = state.latest().unwrap();
            assert_eq!((entry.title.as_str(), entry.level), (title, level));
        }
        assert_eq!(state.pending_toasts.len(), if editor_open { 0 } else { cases.len() });
        assert_eq!(state.unread_count(), cases.len());
    }
}

#[test]
fn short_timestamp_formats_hh_mm_and_filter_matches_errors_and_warnings() {
    assert_eq!(short_timestamp("23:43:56"), "23:43");
    assert_eq!(short_timestamp("22:51"), "22:51");

    let mut log = FeedbackLog::default();
    log.record_with_timestamp(FeedbackLevel::Info, "Info", "ok", "10:00:01");
    log.record_with_timestamp(FeedbackLevel::Warning, "Warn", "slow", "10:00:02");
    log.record_with_timestamp(FeedbackLevel::Error, "Err", "fail", "10:00:03");
    let all: Vec<FeedbackEntry> = log.entries().iter().cloned().collect();

    assert_eq!(filter_visible_entries(&all, false).len(), 3);
    let errs = filter_visible_entries(&all, true);
    assert_eq!(errs.len(), 2);
    assert_eq!(errs[0].title, "Err");
    assert_eq!(errs[1].title, "Warn");
}
