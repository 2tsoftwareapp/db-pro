use super::super::tests::two_rows;
use super::*;

fn renamed(value: &str) -> Vec<(String, UiCell)> {
    vec![("name".to_owned(), UiCell::Text(value.to_owned()))]
}

#[test]
fn the_same_value_is_staged_for_every_row() {
    let (result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    let keys = edit.updatable_keys(&result, &info, &[0, 1]).unwrap();
    edit.stage_values_for_rows((&result, &info), &keys, &renamed("same"))
        .unwrap();

    let mut shown = result.clone();
    edit.overlay(&mut shown, &info);
    assert_eq!(shown.rows[0][1], UiCell::Text("same".to_owned()));
    assert_eq!(shown.rows[1][1], UiCell::Text("same".to_owned()));
}

#[test]
fn rows_are_found_by_key_after_the_page_was_sorted_again() {
    let (mut result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    let keys = edit.updatable_keys(&result, &info, &[0]).unwrap();
    result.rows.reverse();
    edit.stage_values_for_rows((&result, &info), &keys, &renamed("after"))
        .unwrap();

    let mut shown = result.clone();
    edit.overlay(&mut shown, &info);
    assert_eq!(shown.rows[0][1], UiCell::Text("second".to_owned()));
    assert_eq!(shown.rows[1][1], UiCell::Text("after".to_owned()));
}

#[test]
fn nothing_is_staged_when_one_row_left_the_page() {
    let (mut result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    edit.stage_edit(&result, &info, 0, 1, "earlier").unwrap();
    let keys = edit.updatable_keys(&result, &info, &[0, 1]).unwrap();
    result.rows.truncate(1);

    let error = edit
        .stage_values_for_rows((&result, &info), &keys, &renamed("same"))
        .unwrap_err();
    assert!(error.contains("not on the loaded page"));
    let mut shown = result.clone();
    edit.overlay(&mut shown, &info);
    assert_eq!(shown.rows[0][1], UiCell::Text("earlier".to_owned()));
}

#[test]
fn deleting_many_rows_toggles_them_together() {
    let (result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    edit.toggle_rows_delete(&result, &info, &[0]).unwrap();
    // One of the two is staged already, so the other one joins it.
    edit.toggle_rows_delete(&result, &info, &[0, 1]).unwrap();
    assert_eq!(edit.staged_delete_count(), 2);
    edit.toggle_rows_delete(&result, &info, &[0, 1]).unwrap();
    assert_eq!(edit.staged_delete_count(), 0);
}

#[test]
fn an_edited_row_blocks_the_whole_deletion() {
    let (result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    edit.stage_edit(&result, &info, 1, 1, "after").unwrap();
    assert!(edit.toggle_rows_delete(&result, &info, &[0, 1]).is_err());
    assert_eq!(edit.staged_delete_count(), 0);
}

#[test]
fn a_row_staged_for_deletion_cannot_be_updated() {
    let (result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    edit.toggle_rows_delete(&result, &info, &[1]).unwrap();
    assert!(edit.updatable_keys(&result, &info, &[0, 1]).is_err());
    assert!(edit.updatable_keys(&result, &info, &[0]).is_ok());
    assert!(edit.updatable_keys(&result, &info, &[]).is_err());
}

#[test]
fn the_hint_shows_the_shared_value_or_how_many_there_are() {
    let (result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    let keys = edit.updatable_keys(&result, &info, &[0, 1]).unwrap();
    let rows = (&[0, 1][..], keys.as_slice());
    assert_eq!(edit.current_values_hint(&result, rows, "name"), "2 different values");
    edit.stage_edit(&result, &info, 1, 1, "before").unwrap();
    assert_eq!(edit.current_values_hint(&result, rows, "name"), "before");
}

#[test]
fn key_and_computed_columns_are_not_offered_for_an_update() {
    let (_, info) = two_rows();
    assert!(!is_updatable(&info.columns[0]));
    assert!(is_updatable(&info.columns[1]));
    assert!(!is_updatable(&UiTableColumn {
        is_generated: true,
        ..info.columns[1].clone()
    }));
}
