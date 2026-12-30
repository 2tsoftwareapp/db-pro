use super::*;

#[test]
fn shift_selection_selects_a_rectangular_range_from_the_anchor() {
    let mut selection = GridSelection::default();
    selection.select_cell(1, 1, None, false);
    selection.select_cell(3, 2, Some(&[0, 1, 2]), false);

    assert_eq!(
        selection.coordinates(4),
        vec![(1, 1), (1, 2), (2, 1), (2, 2), (3, 1), (3, 2)]
    );
}

#[test]
fn control_selection_toggles_cells_and_rows() {
    let mut selection = GridSelection::default();
    selection.select_cell(0, 0, None, false);
    selection.select_cell(1, 1, None, true);
    selection.select_cell(0, 0, None, true);
    assert_eq!(selection.coordinates(2), vec![(1, 1)]);

    selection.select_row(3, 2, false, false);
    selection.select_row(5, 2, false, true);
    assert_eq!(selection.coordinates(2), vec![(3, 0), (3, 1), (5, 0), (5, 1)]);
}

#[test]
fn select_all_includes_every_cell_and_empty_ranges_are_safe() {
    let mut selection = GridSelection::default();
    selection.select_all(2, 3);
    assert_eq!(selection.coordinates(3).len(), 6);
    selection.select_all(0, 3);
    assert!(selection.is_empty());
}

#[test]
fn select_visible_rows_skips_filtered_out_rows() {
    let mut selection = GridSelection::default();
    selection.select_visible_rows(&[1, 3], 2);
    assert_eq!(selection.coordinates(2), vec![(1, 0), (1, 1), (3, 0), (3, 1)]);
    assert!(!selection.contains(2, 0));
}

#[test]
fn record_navigation_clamps_and_reports_one_based_rows() {
    assert_eq!(RecordNavigation::new(0, 3).previous(), None);
    let navigation = RecordNavigation::new(1, 3);
    assert_eq!(navigation.label(), "Row 2 of 3");
    assert_eq!(navigation.first(), Some(0));
    assert_eq!(navigation.previous(), Some(0));
    assert_eq!(navigation.next(), Some(2));
    assert_eq!(navigation.last(), Some(2));
    assert_eq!(RecordNavigation::new(2, 3).next(), None);
    assert_eq!(RecordNavigation::new(8, 0).label(), "Row 0 of 0");
    assert_eq!(RecordNavigation::new(8, 3).row(), 2);
}

#[test]
fn keyboard_navigation_moves_between_cells_and_wraps_for_tab() {
    assert_eq!(navigate_cell(0, 1, 2, 2, CellMove::Right), None);
    assert_eq!(navigate_cell(0, 1, 2, 2, CellMove::Next), Some((1, 0)));
    assert_eq!(navigate_cell(1, 0, 2, 2, CellMove::Previous), Some((0, 1)));
    assert_eq!(navigate_cell(0, 0, 2, 2, CellMove::Up), None);
    assert_eq!(navigate_cell(2, 0, 2, 2, CellMove::Next), None);
}

#[test]
fn navigation_skips_hidden_columns_and_filtered_rows() {
    let (rows, columns) = ([1, 4], [0, 3]);
    assert_eq!(navigate_shown((1, 0), &rows, &columns, CellMove::Right), Some((1, 3)));
    assert_eq!(navigate_shown((1, 3), &rows, &columns, CellMove::Next), Some((4, 0)));
    assert_eq!(navigate_shown((4, 3), &rows, &columns, CellMove::Down), None);
    assert_eq!(navigate_shown((2, 0), &rows, &columns, CellMove::Down), None);
}

#[test]
fn tsv_round_trip_preserves_tabs_quotes_and_newlines() {
    let rows = vec![
        vec!["plain".to_owned(), "tab\tvalue".to_owned()],
        vec!["quote \"value\"".to_owned(), "line\nbreak".to_owned()],
    ];
    assert_eq!(parse_tsv(&encode_tsv(&rows)), rows);
    assert_eq!(
        parse_tsv("a\tb\r\nc\td\r\n"),
        vec![
            vec![String::from("a"), String::from("b")],
            vec![String::from("c"), String::from("d")],
        ]
    );
    assert_eq!(parse_tsv("a\t"), vec![vec![String::from("a"), String::new()]]);
}

#[test]
fn touched_rows_count_rows_and_single_cells_once() {
    let mut selection = GridSelection::default();
    selection.select_cell(3, 1, None, false);
    selection.select_cell(4, 2, Some(&[0, 1, 2]), false);
    assert_eq!(selection.touched_rows().into_iter().collect::<Vec<_>>(), [3, 4]);
    selection.select_row(7, 3, false, false);
    assert_eq!(selection.touched_rows().into_iter().collect::<Vec<_>>(), [7]);
}

#[test]
fn ticked_rows_win_over_the_selected_cells() {
    let mut selection = GridSelection::default();
    selection.select_cell(4, 1, None, false);
    assert_eq!(selection.target_rows(), [4]);
    selection.toggle_checked(2);
    selection.toggle_checked(0);
    assert_eq!(selection.target_rows(), [0, 2]);
    selection.toggle_checked(0);
    selection.toggle_checked(2);
    assert_eq!(selection.target_rows(), [4]);
}

#[test]
fn moving_between_cells_keeps_the_ticks() {
    let mut selection = GridSelection::default();
    selection.toggle_checked(2);
    selection.select_cell(4, 1, None, false);
    assert_eq!(selection.target_rows(), [2]);
}

#[test]
fn hidden_ticks_do_not_count_as_shown_ones() {
    let mut selection = GridSelection::default();
    selection.set_checked([1, 5, 7]);
    assert_eq!(selection.checked_among([0, 1, 2]), 1);
    assert_eq!(selection.checked_among([5, 7]), 2);
    assert_eq!(selection.checked_among([]), 0);
}

#[test]
fn ticked_rows_are_exported_over_a_touched_cell() {
    let mut selection = GridSelection::default();
    selection.select_cell(4, 1, None, false);
    assert_eq!(selection.picked_rows().into_iter().collect::<Vec<_>>(), [4]);
    selection.toggle_checked(2);
    selection.toggle_checked(0);
    assert_eq!(selection.picked_rows().into_iter().collect::<Vec<_>>(), [0, 2]);
}

#[test]
fn target_rows_is_picked_rows_as_a_vec_in_every_state() {
    let mut selection = GridSelection::default();
    let agree = |selection: &GridSelection| {
        assert_eq!(
            selection.target_rows(),
            selection.picked_rows().into_iter().collect::<Vec<_>>()
        );
    };
    agree(&selection);
    selection.select_cell(4, 1, None, false);
    agree(&selection);
    selection.toggle_checked(2);
    selection.toggle_checked(0);
    agree(&selection);
}

#[test]
fn extending_across_a_pinned_key_uses_display_order() {
    let mut selection = GridSelection::default();
    selection.select_cell(1, 3, None, false);
    selection.select_cell(2, 0, Some(&[3, 0, 1, 2]), false);
    assert_eq!(selection.coordinates(4), [(1, 0), (1, 3), (2, 0), (2, 3)]);
}
