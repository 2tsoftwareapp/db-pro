//! Tests for `../table_data_edit/conflict.rs`.
use super::super::tests::two_rows;
use super::*;
use db_pro_protocol::{UiColumn, UiTableColumn, UiTableMutation};

fn text(value: &str) -> UiCell {
    UiCell::Text(value.to_owned())
}

/// Row 7 has two staged cells and row 8 one; another writer changed `name` of row 7.
fn conflicted() -> (UiQueryResult, UiTableInfo, TableDataEdit) {
    let (mut result, mut info) = two_rows();
    result.columns.push(UiColumn {
        name: "note".to_owned(),
        data_type: "text".to_owned(),
        nullable: true,
    });
    info.columns.push(UiTableColumn {
        name: "note".to_owned(),
        data_type: "text".to_owned(),
        nullable: true,
        ..Default::default()
    });
    for row in &mut result.rows {
        row.push(text("old note"));
    }
    let mut edit = TableDataEdit::new();
    edit.stage_edit(&result, &info, 0, 1, "mine").unwrap();
    edit.stage_edit(&result, &info, 0, 2, "my note").unwrap();
    edit.stage_edit(&result, &info, 1, 1, "other row").unwrap();
    assert!(edit.mark_conflict(0));
    (result, info, edit)
}

fn live(result: &UiQueryResult, name: &str) -> UiQueryResult {
    let mut live = result.clone();
    live.rows.truncate(1);
    live.rows[0][1] = text(name);
    live
}

fn original_of(edit: &TableDataEdit, mutation: usize) -> Vec<UiCell> {
    match &edit.mutations()[mutation] {
        UiTableMutation::Update { original_values, .. } => original_values.clone(),
        other => panic!("expected an update, got {other:?}"),
    }
}

#[test]
fn the_conflict_shows_original_current_and_pending_side_by_side() {
    let (mut result, info, mut edit) = conflicted();
    edit.conflict_mut().unwrap().receive(&live(&result, "theirs"));
    let cells = edit.conflict_cells();
    assert_eq!(cells.len(), 2);
    assert_eq!(cells[0].original, text("before"));
    assert_eq!(cells[0].current, Some(text("theirs")));
    assert_eq!(cells[0].pending, text("mine"));
    assert!(cells[0].changed() && !cells[1].changed());

    edit.show_live_row(&mut result, &info);
    assert_eq!(result.rows[0][1], text("theirs"));
    assert_eq!(result.rows[1][1], text("second"));
}

#[test]
fn keeping_the_database_value_drops_only_the_contested_cell() {
    let (result, _, mut edit) = conflicted();
    edit.conflict_mut().unwrap().receive(&live(&result, "theirs"));
    edit.keep_database_values();
    assert!(edit.conflict().is_none());
    assert_eq!(edit.staged_count(), 2);
    assert_eq!(original_of(&edit, 0), [text("old note")]);
}

#[test]
fn restaging_guards_the_same_value_with_what_is_in_the_database_now() {
    let (result, _, mut edit) = conflicted();
    edit.conflict_mut().unwrap().receive(&live(&result, "theirs"));
    edit.restage_conflict();
    assert!(edit.conflict().is_none());
    assert_eq!(edit.staged_count(), 3);
    assert_eq!(original_of(&edit, 0), [text("theirs"), text("old note")]);
}

#[test]
fn restaging_a_value_the_database_already_has_leaves_nothing_to_send() {
    let (result, _, mut edit) = conflicted();
    edit.conflict_mut().unwrap().receive(&live(&result, "mine"));
    edit.restage_conflict();
    assert_eq!(edit.staged_count(), 2);
}

#[test]
fn a_deleted_row_can_only_be_given_up() {
    let (mut result, _, mut edit) = conflicted();
    result.rows.clear();
    edit.conflict_mut().unwrap().receive(&result);
    edit.restage_conflict();
    assert!(edit.conflict().is_some(), "there is no row to guard the value with");
    edit.keep_database_values();
    assert_eq!(edit.staged_count(), 1, "the other row's edit stays");
}

#[test]
fn a_refused_delete_is_found_after_the_updates() {
    let (result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    edit.stage_edit(&result, &info, 0, 1, "after").unwrap();
    edit.toggle_rows_delete(&result, &info, &[1]).unwrap();
    assert!(edit.mark_conflict(1));
    assert!(edit.conflict().unwrap().is_delete());
    edit.conflict_mut().unwrap().live = LiveRow::Missing;
    edit.keep_database_values();
    assert_eq!(edit.staged_delete_count(), 0);
    assert_eq!(edit.staged_count(), 1);
    assert!(!edit.mark_conflict(5));
}

#[test]
fn the_row_is_read_again_by_its_typed_key() {
    let (_, _, edit) = conflicted();
    let condition = edit.conflict().unwrap().row_condition().unwrap();
    let UiRowCondition::All(parts) = condition else {
        panic!("expected one comparison per key column");
    };
    assert!(matches!(
        &parts[..],
        [UiRowCondition::Compare { column, value, .. }] if column.data_type == "integer" && value == "7"
    ));
}
