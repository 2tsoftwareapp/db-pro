use super::*;

const STATES: [RowState; 4] = [
    RowState::Clean,
    RowState::Modified,
    RowState::Deleted,
    RowState::Conflict,
];

fn entry(entries: &[GridMenuEntry], action: GridMenuAction) -> Option<GridMenuEntry> {
    entries.iter().copied().find(|entry| entry.action == action)
}

#[test]
fn labels_are_short_and_delete_comes_last() {
    for state in STATES {
        let entries = grid_menu_entries(state, true);
        for entry in &entries {
            assert!(entry.label.len() <= 14, "{} is too long", entry.label);
            assert!(
                entry.label.split(' ').count() <= 2,
                "{} has too many words",
                entry.label
            );
        }
        if entry(&entries, GridMenuAction::DeleteRow).is_some() {
            assert_eq!(entries.last().unwrap().action, GridMenuAction::DeleteRow);
        }
    }
}

#[test]
fn a_row_that_cannot_be_edited_still_offers_reading_actions() {
    let entries = grid_menu_entries(RowState::Clean, false);
    for action in [
        GridMenuAction::EditCell,
        GridMenuAction::Paste,
        GridMenuAction::DeleteRow,
    ] {
        assert!(!entry(&entries, action).unwrap().enabled);
    }
    for action in [
        GridMenuAction::Copy,
        GridMenuAction::FilterValue,
        GridMenuAction::Refresh,
    ] {
        assert!(entry(&entries, action).unwrap().enabled);
    }
}

#[test]
fn staged_rows_are_reverted_instead_of_deleted() {
    let clean = grid_menu_entries(RowState::Clean, true);
    assert!(entry(&clean, GridMenuAction::RevertRow).is_none());
    let deleted = grid_menu_entries(RowState::Deleted, true);
    assert!(entry(&deleted, GridMenuAction::RevertRow).unwrap().enabled);
    assert!(entry(&deleted, GridMenuAction::DeleteRow).is_none());
    assert!(!entry(&deleted, GridMenuAction::EditCell).unwrap().enabled);
    let modified = grid_menu_entries(RowState::Modified, true);
    assert!(!entry(&modified, GridMenuAction::DeleteRow).unwrap().enabled);
}
