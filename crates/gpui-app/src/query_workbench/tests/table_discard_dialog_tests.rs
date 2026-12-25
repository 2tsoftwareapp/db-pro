use super::*;

#[test]
fn the_dialog_only_promises_nothing_was_sent_when_that_is_known() {
    assert!(consequence(false, "PostgreSQL").contains("None of these changes was submitted"));
    let unknown = consequence(true, "PostgreSQL");
    assert!(unknown.contains("may have reached PostgreSQL"));
    assert!(!unknown.contains("None of these"));
}
