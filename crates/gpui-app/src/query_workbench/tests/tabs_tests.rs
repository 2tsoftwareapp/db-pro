use super::*;

#[test]
fn pinned_tabs_sort_first_without_reordering_within_groups() {
    assert_eq!(ordered_tab_indices([false, true, false, true]), [1, 3, 0, 2]);
}

#[test]
fn close_others_excludes_the_context_tab() {
    assert_eq!(close_tab_indices(2, 5, CloseTabScope::Others), [0, 1, 3, 4]);
}

#[test]
fn close_to_the_right_excludes_the_context_tab_and_left_side() {
    assert_eq!(close_tab_indices(2, 5, CloseTabScope::ToTheRight), [3, 4]);
}
