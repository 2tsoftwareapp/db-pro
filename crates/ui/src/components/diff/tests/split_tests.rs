use super::super::model::{build_review_diff, build_unified_diff, DiffOptions, ReviewDiffInput};
use super::*;

fn diff(before: &str, after: &str, context_lines: usize) -> UnifiedDiff {
    build_unified_diff(before, after, DiffOptions { context_lines })
}

#[test]
fn replacement_pairs_removed_and_added_lines_on_one_row() {
    let split = build_split_diff(&diff("alpha\nold value\nomega", "alpha\nnew value\nomega", 1));

    assert_eq!(split.hunk_row_starts, vec![0]);
    assert_eq!(split.rows.len(), 3);
    assert_eq!(split.rows[0].old, split.rows[0].new);
    assert_eq!(split.rows[1].old, Some(DiffLine::removed(2, "old value")));
    assert_eq!(split.rows[1].new, Some(DiffLine::added(2, "new value")));
    assert_eq!(split.rows[2].hunk_index, 0);
    assert_eq!(split.rows[2].old, split.rows[2].new);
}

#[test]
fn unequal_change_runs_preserve_order_and_pad_the_missing_side() {
    let split = build_split_diff(&diff("a\nb\nc", "x", 0));

    assert_eq!(split.rows.len(), 3);
    assert_eq!(split.rows[0].old, Some(DiffLine::removed(1, "a")));
    assert_eq!(split.rows[0].new, Some(DiffLine::added(1, "x")));
    assert_eq!(split.rows[1].old, Some(DiffLine::removed(2, "b")));
    assert_eq!(split.rows[1].new, None);
    assert_eq!(split.rows[2].old, Some(DiffLine::removed(3, "c")));
    assert_eq!(split.rows[2].new, None);
}

#[test]
fn insert_only_rows_have_an_empty_old_side() {
    let split = build_split_diff(&diff("alpha\nomega", "alpha\ninserted\nomega", 0));

    assert_eq!(split.rows.len(), 1);
    assert_eq!(split.rows[0].old, None);
    assert_eq!(split.rows[0].new, Some(DiffLine::added(2, "inserted")));
}

#[test]
fn hunk_starts_track_shared_row_offsets() {
    let before = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine";
    let after = "one\ntwo\nTHREE\nfour\nfive\nsix\nSEVEN\neight\nnine";
    let split = build_split_diff(&diff(before, after, 1));

    assert_eq!(split.hunk_row_starts, vec![0, 3]);
    assert_eq!(split.rows[0].hunk_index, 0);
    assert_eq!(split.rows[2].hunk_index, 0);
    assert_eq!(split.rows[3].hunk_index, 1);
    assert_eq!(split.rows[5].hunk_index, 1);
}

#[test]
fn split_rows_preserve_every_source_line_and_put_context_on_both_sides() {
    let unified = diff("alpha\nolđ\nomega\nlast", "alpha\nnew\nomega\ninserted\nlast", 0);
    let split = build_split_diff(&unified);

    let expected_old = unified
        .hunks
        .iter()
        .flat_map(|hunk| &hunk.lines)
        .filter(|line| line.line_type != DiffLineType::Added)
        .cloned()
        .collect::<Vec<_>>();
    let expected_new = unified
        .hunks
        .iter()
        .flat_map(|hunk| &hunk.lines)
        .filter(|line| line.line_type != DiffLineType::Removed)
        .cloned()
        .collect::<Vec<_>>();
    let actual_old = split.rows.iter().filter_map(|row| row.old.clone()).collect::<Vec<_>>();
    let actual_new = split.rows.iter().filter_map(|row| row.new.clone()).collect::<Vec<_>>();

    assert_eq!(actual_old, expected_old);
    assert_eq!(actual_new, expected_new);
}

#[test]
fn stale_diff_has_no_split_rows_or_hunk_targets() {
    let unified = build_review_diff(
        ReviewDiffInput {
            expected_base: "old",
            current_base: "changed",
            proposed: "new",
        },
        DiffOptions::default(),
    );

    let split = build_split_diff(&unified);
    assert!(split.rows.is_empty());
    assert!(split.hunk_row_starts.is_empty());
}
