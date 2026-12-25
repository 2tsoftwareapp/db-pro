use super::*;

#[test]
fn rows_are_counted_in_words() {
    assert_eq!(counted_rows(1), "1 row");
    assert_eq!(counted_rows(12), "12 rows");
}

#[test]
fn the_note_says_when_stored_rows_are_sent() {
    assert!(egress_note(false).contains("No stored rows are sent"));
    assert!(egress_note(true).contains("up to 5 loaded rows"));
}
