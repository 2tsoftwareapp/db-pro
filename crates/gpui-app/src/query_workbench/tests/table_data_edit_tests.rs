use super::*;

pub(in crate::query_workbench) fn fixture() -> (UiQueryResult, UiTableInfo) {
    let result = UiQueryResult {
        columns: vec![
            db_pro_protocol::UiColumn {
                name: "id".to_owned(),
                data_type: "integer".to_owned(),
                nullable: false,
            },
            db_pro_protocol::UiColumn {
                name: "name".to_owned(),
                data_type: "text".to_owned(),
                nullable: false,
            },
        ],
        rows: vec![vec![UiCell::Number("7".to_owned()), UiCell::Text("before".to_owned())]],
        row_count: 1,
        duration_ms: 0,
    };
    let info = UiTableInfo {
        schema: "public".to_owned(),
        name: "items".to_owned(),
        row_count: Some(1),
        columns: vec![
            db_pro_protocol::UiTableColumn {
                name: "id".to_owned(),
                data_type: "integer".to_owned(),
                is_primary_key: true,
                ..Default::default()
            },
            db_pro_protocol::UiTableColumn {
                name: "name".to_owned(),
                data_type: "text".to_owned(),
                nullable: false,
                ..Default::default()
            },
        ],
        primary_key: Some(vec!["id".to_owned()]),
        indexes: Vec::new(),
        foreign_keys: Vec::new(),
        check_constraints: Vec::new(),
        dependencies: Vec::new(),
    };
    (result, info)
}

pub(in crate::query_workbench) fn two_rows() -> (UiQueryResult, UiTableInfo) {
    let (mut result, info) = fixture();
    result
        .rows
        .push(vec![UiCell::Number("8".to_owned()), UiCell::Text("second".to_owned())]);
    (result, info)
}

#[test]
fn staged_cell_edit_overlays_and_reverting_to_original_clears_change() {
    let (result, info) = fixture();
    let mut edit = TableDataEdit::new();
    edit.stage_edit(&result, &info, 0, 1, "after").unwrap();
    assert_eq!(edit.staged_count(), 1);

    let mut overlay = result.clone();
    edit.overlay(&mut overlay, &info);
    assert_eq!(overlay.rows[0][1], UiCell::Text("after".to_owned()));

    edit.stage_edit(&result, &info, 0, 1, "before").unwrap();
    assert_eq!(edit.staged_count(), 0);
}

#[test]
fn pasted_edits_are_all_or_nothing_when_a_later_cell_is_invalid() {
    let (result, info) = fixture();
    let mut edit = TableDataEdit::new();
    let err = edit
        .stage_pasted_cells(
            &result,
            &info,
            &[0],
            &[1],
            &[vec!["after".to_owned(), "out of bounds".to_owned()]],
        )
        .unwrap_err();
    assert!(err.contains("do not fit"));
    assert_eq!(edit.staged_count(), 0);
}

#[test]
fn rows_without_primary_keys_reject_updates() {
    let (result, mut info) = fixture();
    info.primary_key = None;
    let err = TableDataEdit::new()
        .stage_edit(&result, &info, 0, 1, "after")
        .unwrap_err();
    assert!(err.contains("no primary key"));
}

#[test]
fn pending_delete_can_be_staged_and_undone() {
    let (result, info) = fixture();
    let mut edit = TableDataEdit::new();
    edit.toggle_rows_delete(&result, &info, &[0]).unwrap();
    assert_eq!(edit.row_state(&result, &info, 0), review::RowState::Deleted);
    assert_eq!(edit.staged_count(), 1);
    edit.toggle_rows_delete(&result, &info, &[0]).unwrap();
    assert_eq!(edit.row_state(&result, &info, 0), review::RowState::Clean);
    assert_eq!(edit.staged_count(), 0);
}

#[test]
fn enum_edits_accept_only_introspected_labels() {
    let (result, mut info) = fixture();
    info.columns[1].enum_labels = vec!["draft".to_owned(), "sent".to_owned()];
    let mut edit = TableDataEdit::new();
    assert!(edit.stage_edit(&result, &info, 0, 1, "sent").is_ok());
    assert_eq!(edit.staged_count(), 1);
    assert!(edit.stage_edit(&result, &info, 0, 1, "unknown").is_err());
}

#[test]
fn an_open_cell_draft_blocks_a_reload() {
    let mut edit = TableDataEdit::new();
    assert!(!edit.blocks_reload());
    edit.begin_edit(0, 0);
    assert!(edit.blocks_reload());
    edit.cancel_edit();
    assert!(!edit.blocks_reload());
}
