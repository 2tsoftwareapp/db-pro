use super::*;

#[test]
fn equal_text_from_different_lines_gets_different_ids() {
    let first = label_id("Saving".into());
    let second = label_id("Saving".into());
    assert_ne!(first, second);
}

#[test]
fn one_line_tells_its_labels_apart_by_text() {
    let ids: Vec<_> = ["a", "b", "a"].into_iter().map(|text| label_id(text.into())).collect();
    assert_ne!(ids[0], ids[1]);
    assert_eq!(ids[0], ids[2]);
}
