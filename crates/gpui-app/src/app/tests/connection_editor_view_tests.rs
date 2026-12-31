use super::*;

#[test]
fn title_distinguishes_new_connections_from_saved_names() {
    assert_eq!(editor_title(None), "New connection");
    assert_eq!(editor_title(Some("Hà Nội QA")), "Edit Hà Nội QA");
}
