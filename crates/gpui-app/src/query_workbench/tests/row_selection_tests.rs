use super::*;

fn picked(selection: &RowSelection) -> Vec<usize> {
    selection.rows().iter().copied().collect()
}

/// Rows on screen, top to bottom, as a sort by a column would show them.
const SHOWN: [usize; 5] = [4, 0, 3, 1, 2];

fn click(selection: &mut RowSelection, row: usize, click: RowClick) {
    selection.click(
        row,
        click,
        |row| SHOWN.iter().position(|shown| *shown == row),
        |position| SHOWN.get(position).copied(),
    );
}

#[test]
fn a_plain_click_keeps_only_that_row() {
    let mut selection = RowSelection::default();
    click(&mut selection, 0, RowClick::Replace);
    click(&mut selection, 3, RowClick::Replace);
    assert_eq!(picked(&selection), [3]);
}

#[test]
fn a_range_follows_the_order_on_screen_and_keeps_its_start() {
    let mut selection = RowSelection::default();
    click(&mut selection, 0, RowClick::Replace);
    click(&mut selection, 1, RowClick::Extend);
    assert_eq!(picked(&selection), [0, 1, 3]);
    click(&mut selection, 4, RowClick::Extend);
    assert_eq!(picked(&selection), [0, 4]);
}

#[test]
fn a_toggle_adds_and_removes_one_row() {
    let mut selection = RowSelection::default();
    click(&mut selection, 0, RowClick::Replace);
    click(&mut selection, 2, RowClick::Toggle);
    click(&mut selection, 0, RowClick::Toggle);
    assert_eq!(picked(&selection), [2]);
    assert!(selection.contains(2) && !selection.contains(0));
}

#[test]
fn a_range_without_a_start_is_the_clicked_row() {
    let mut selection = RowSelection::default();
    click(&mut selection, 3, RowClick::Extend);
    assert_eq!(picked(&selection), [3]);
    selection.clear();
    assert_eq!(selection.len(), 0);
}
