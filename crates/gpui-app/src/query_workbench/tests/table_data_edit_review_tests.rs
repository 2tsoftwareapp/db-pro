//! Tests for `../table_data_edit/review.rs`.
use super::super::tests::{fixture, two_rows};
use super::*;

#[test]
fn entries_follow_the_order_the_changes_are_sent_in() {
    let (result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    edit.stage_edit(&result, &info, 0, 1, "after").unwrap();
    edit.toggle_rows_delete(&result, &info, &[1]).unwrap();
    edit.stage_capture_insert(&info.columns[1..], &[UiCell::Text("fresh".to_owned())]);

    let entries = edit.staged_entries();
    let titles: Vec<String> = entries.iter().map(StagedEntry::title).collect();
    assert_eq!(titles, ["id = 7 · name", "id = 8", "New row"]);
    assert_eq!(entries[0].before.as_deref(), Some("before"));
    assert_eq!(entries[0].after.as_deref(), Some("after"));
    assert_eq!(entries[2].after.as_deref(), Some("name = fresh"));
    assert_eq!(edit.mutations().len(), 3);
    assert_eq!(
        entries.iter().map(|entry| entry.mutation_index).collect::<Vec<_>>(),
        [0, 1, 2]
    );
    assert_eq!(edit.staged_summary(), "1 update, 1 insert, 1 delete");
}

#[test]
fn reverting_one_change_leaves_the_others() {
    let (result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    edit.stage_edit(&result, &info, 0, 1, "after").unwrap();
    edit.toggle_rows_delete(&result, &info, &[1]).unwrap();
    edit.review_open = true;

    edit.revert(StagedRef::Cell { row: 0, cell: 0 });
    assert_eq!(edit.staged_summary(), "1 delete");
    assert!(edit.review_open);
    edit.revert(StagedRef::Delete(0));
    assert_eq!(edit.staged_count(), 0);
    assert!(!edit.review_open, "an empty review closes");
    edit.revert(StagedRef::Insert(4));
}

#[test]
fn a_row_reports_its_state_and_can_be_taken_back_whole() {
    let (result, info) = fixture();
    let mut edit = TableDataEdit::new();
    assert_eq!(edit.row_state(&result, &info, 0), RowState::Clean);
    edit.stage_edit(&result, &info, 0, 1, "after").unwrap();
    assert_eq!(edit.row_state(&result, &info, 0), RowState::Modified);
    let (_, original, staged) = edit.staged_cell(&result, &info, (0, 1)).expect("a staged cell");
    assert_eq!(original, &UiCell::Text("before".to_owned()));
    assert_eq!(staged, &UiCell::Text("after".to_owned()));
    edit.revert_row(&result, &info, 0);
    assert_eq!(edit.row_state(&result, &info, 0), RowState::Clean);
    edit.toggle_rows_delete(&result, &info, &[0]).unwrap();
    assert_eq!(edit.row_state(&result, &info, 0), RowState::Deleted);
}
