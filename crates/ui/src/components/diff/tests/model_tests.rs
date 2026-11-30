//! Tests for `../model.rs` (kept separate from rendering).
use super::*;

fn only_hunk(diff: &UnifiedDiff) -> &DiffHunk {
    assert_eq!(diff.hunks.len(), 1, "expected one hunk: {diff:#?}");
    &diff.hunks[0]
}

#[test]
fn identical_text_has_no_hunks_and_identity_line_mappings() {
    let diff = build_unified_diff("first\nsecond\nthird", "first\nsecond\nthird", DiffOptions::default());

    assert_eq!(diff.status, DiffStatus::Current);
    assert!(diff.hunks.is_empty());
    assert_eq!(diff.old_to_new, vec![Some(1), Some(2), Some(3)]);
    assert_eq!(diff.new_to_old, vec![Some(1), Some(2), Some(3)]);
}

#[test]
fn two_empty_sides_have_no_hunks_or_line_mappings() {
    let diff = build_unified_diff("", "", DiffOptions::default());

    assert_eq!(diff.status, DiffStatus::Current);
    assert!(diff.hunks.is_empty());
    assert!(diff.old_to_new.is_empty());
    assert!(diff.new_to_old.is_empty());
}

#[test]
fn empty_before_uses_a_zero_length_old_range_for_additions() {
    let diff = build_unified_diff("", "alpha\nbeta", DiffOptions::default());
    let hunk = only_hunk(&diff);

    assert_eq!(hunk.old_range, LineRange { start: 0, count: 0 });
    assert_eq!(hunk.new_range, LineRange { start: 1, count: 2 });
    assert_eq!(
        hunk.lines,
        vec![DiffLine::added(1, "alpha"), DiffLine::added(2, "beta")]
    );
    assert!(diff.old_to_new.is_empty());
    assert_eq!(diff.new_to_old, vec![None, None]);
}

#[test]
fn empty_after_uses_a_zero_length_new_range_for_deletions() {
    let diff = build_unified_diff("alpha\nbeta", "", DiffOptions::default());
    let hunk = only_hunk(&diff);

    assert_eq!(hunk.old_range, LineRange { start: 1, count: 2 });
    assert_eq!(hunk.new_range, LineRange { start: 0, count: 0 });
    assert_eq!(
        hunk.lines,
        vec![DiffLine::removed(1, "alpha"), DiffLine::removed(2, "beta")]
    );
    assert_eq!(diff.old_to_new, vec![None, None]);
    assert!(diff.new_to_old.is_empty());
}

#[test]
fn insertion_maps_unchanged_lines_to_their_shifted_new_positions() {
    let options = DiffOptions { context_lines: 0 };
    let diff = build_unified_diff("alpha\nbeta\ngamma", "alpha\ninserted\nbeta\ngamma", options);
    let hunk = only_hunk(&diff);

    assert_eq!(hunk.old_range, LineRange { start: 1, count: 0 });
    assert_eq!(hunk.new_range, LineRange { start: 2, count: 1 });
    assert_eq!(hunk.lines, vec![DiffLine::added(2, "inserted")]);
    assert_eq!(diff.old_to_new, vec![Some(1), Some(3), Some(4)]);
    assert_eq!(diff.new_to_old, vec![Some(1), None, Some(2), Some(3)]);
}

#[test]
fn deletion_maps_surviving_lines_and_leaves_deleted_lines_unmapped() {
    let options = DiffOptions { context_lines: 0 };
    let diff = build_unified_diff("alpha\nremoved\nbeta\ngamma", "alpha\nbeta\ngamma", options);
    let hunk = only_hunk(&diff);

    assert_eq!(hunk.old_range, LineRange { start: 2, count: 1 });
    assert_eq!(hunk.new_range, LineRange { start: 1, count: 0 });
    assert_eq!(hunk.lines, vec![DiffLine::removed(2, "removed")]);
    assert_eq!(diff.old_to_new, vec![Some(1), None, Some(2), Some(3)]);
    assert_eq!(diff.new_to_old, vec![Some(1), Some(3), Some(4)]);
}

#[test]
fn replacement_orders_removed_before_added_and_maps_only_context_lines() {
    let options = DiffOptions { context_lines: 1 };
    let diff = build_unified_diff("alpha\nold value\nomega", "alpha\nnew value\nomega", options);
    let hunk = only_hunk(&diff);

    assert_eq!(hunk.old_range, LineRange { start: 1, count: 3 });
    assert_eq!(hunk.new_range, LineRange { start: 1, count: 3 });
    assert_eq!(
        hunk.lines,
        vec![
            DiffLine::context(1, 1, "alpha"),
            DiffLine::removed(2, "old value"),
            DiffLine::added(2, "new value"),
            DiffLine::context(3, 3, "omega"),
        ]
    );
    assert_eq!(diff.old_to_new, vec![Some(1), None, Some(3)]);
    assert_eq!(diff.new_to_old, vec![Some(1), None, Some(3)]);
}

#[test]
fn zero_context_omits_unchanged_rows_from_hunks() {
    let options = DiffOptions { context_lines: 0 };
    let diff = build_unified_diff("alpha\nold\nomega", "alpha\nnew\nomega", options);
    let hunk = only_hunk(&diff);

    assert_eq!(hunk.old_range, LineRange { start: 2, count: 1 });
    assert_eq!(hunk.new_range, LineRange { start: 2, count: 1 });
    assert_eq!(hunk.lines, vec![DiffLine::removed(2, "old"), DiffLine::added(2, "new")]);
    assert_eq!(diff.old_to_new, vec![Some(1), None, Some(3)]);
    assert_eq!(diff.new_to_old, vec![Some(1), None, Some(3)]);
}

#[test]
fn configurable_context_bounds_multiple_hunks() {
    let before = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine";
    let after = "one\ntwo\nTHREE\nfour\nfive\nsix\nSEVEN\neight\nnine";
    let options = DiffOptions { context_lines: 1 };
    let diff = build_unified_diff(before, after, options);

    assert_eq!(diff.hunks.len(), 2);
    assert_eq!(diff.hunks[0].old_range, LineRange { start: 2, count: 3 });
    assert_eq!(diff.hunks[0].new_range, LineRange { start: 2, count: 3 });
    assert_eq!(
        diff.hunks[0].lines,
        vec![
            DiffLine::context(2, 2, "two"),
            DiffLine::removed(3, "three"),
            DiffLine::added(3, "THREE"),
            DiffLine::context(4, 4, "four"),
        ]
    );
    assert_eq!(diff.hunks[1].old_range, LineRange { start: 6, count: 3 });
    assert_eq!(diff.hunks[1].new_range, LineRange { start: 6, count: 3 });
    assert_eq!(
        diff.hunks[1].lines,
        vec![
            DiffLine::context(6, 6, "six"),
            DiffLine::removed(7, "seven"),
            DiffLine::added(7, "SEVEN"),
            DiffLine::context(8, 8, "eight"),
        ]
    );
}

#[test]
fn adjacent_context_windows_merge_without_omitting_an_unchanged_line() {
    let before = "one\ntwo\nthree\nfour\nfive";
    let after = "one\nTWO\nthree\nfour\nFIVE";
    let options = DiffOptions { context_lines: 1 };
    let diff = build_unified_diff(before, after, options);
    let hunk = only_hunk(&diff);

    assert_eq!(hunk.old_range, LineRange { start: 1, count: 5 });
    assert_eq!(hunk.new_range, LineRange { start: 1, count: 5 });
    assert_eq!(hunk.lines.len(), 7);
    assert_eq!(hunk.lines[3], DiffLine::context(3, 3, "three"));
    assert_eq!(hunk.lines[4], DiffLine::context(4, 4, "four"));
}

#[test]
fn separated_context_windows_remain_ordered_when_a_line_must_be_omitted() {
    let before = "one\ntwo\nthree\nfour\nfive\nsix\nseven";
    let after = "one\nTWO\nthree\nfour\nfive\nSIX\nseven";
    let options = DiffOptions { context_lines: 1 };
    let diff = build_unified_diff(before, after, options);

    assert_eq!(diff.hunks.len(), 2);
    assert_eq!(diff.hunks[0].old_range, LineRange { start: 1, count: 3 });
    assert_eq!(diff.hunks[1].old_range, LineRange { start: 5, count: 3 });
    assert!(diff.hunks[0].lines.iter().all(|line| line.content != "four"));
    assert!(diff.hunks[1].lines.iter().all(|line| line.content != "four"));
}

#[test]
fn repeated_lines_have_a_stable_deterministic_alignment() {
    let options = DiffOptions { context_lines: 0 };
    let first = build_unified_diff("x\na\nx", "a\nx", options);
    let second = build_unified_diff("x\na\nx", "a\nx", options);
    let hunk = only_hunk(&first);

    assert_eq!(first, second);
    assert_eq!(hunk.lines, vec![DiffLine::removed(1, "x")]);
    assert_eq!(first.old_to_new, vec![None, Some(1), Some(2)]);
    assert_eq!(first.new_to_old, vec![Some(2), Some(3)]);
}

#[test]
fn stale_base_is_explicit_and_does_not_publish_a_misleading_patch() {
    let input = ReviewDiffInput {
        expected_base: "alpha\noriginal",
        current_base: "alpha\nconcurrently changed",
        proposed: "alpha\nproposed",
    };
    let diff = build_review_diff(input, DiffOptions::default());

    assert_eq!(diff.status, DiffStatus::StaleBase);
    assert!(diff.hunks.is_empty());
    assert!(diff.old_to_new.is_empty());
    assert!(diff.new_to_old.is_empty());
}

#[test]
fn matching_base_versions_publish_the_current_review_diff() {
    let input = ReviewDiffInput {
        expected_base: "alpha\noriginal",
        current_base: "alpha\noriginal",
        proposed: "alpha\nproposed",
    };
    let diff = build_review_diff(input, DiffOptions { context_lines: 0 });

    assert_eq!(diff.status, DiffStatus::Current);
    assert_eq!(
        only_hunk(&diff).lines,
        vec![DiffLine::removed(2, "original"), DiffLine::added(2, "proposed")]
    );
}

#[test]
fn final_line_terminators_do_not_create_phantom_rows() {
    let diff = build_unified_diff("alpha\n", "alpha\n", DiffOptions::default());
    let added_blank_line = build_unified_diff("alpha", "alpha\n\n", DiffOptions { context_lines: 0 });

    assert!(diff.hunks.is_empty());
    assert_eq!(diff.old_to_new, vec![Some(1)]);
    assert_eq!(only_hunk(&added_blank_line).lines, vec![DiffLine::added(2, "")]);
}

fn lcs_length(before: &[&str], after: &[&str]) -> usize {
    let mut previous = vec![0; after.len() + 1];
    for before_line in before {
        let mut current = vec![0; after.len() + 1];
        for (after_index, after_line) in after.iter().enumerate() {
            current[after_index + 1] = if before_line == after_line {
                previous[after_index] + 1
            } else {
                previous[after_index + 1].max(current[after_index])
            };
        }
        previous = current;
    }
    previous[after.len()]
}

fn binary_text(len: usize, bits: usize) -> String {
    (0..len)
        .map(|index| if bits & (1 << index) == 0 { "a" } else { "b" })
        .collect::<Vec<_>>()
        .join("\n")
}

fn apply_diff(diff: &UnifiedDiff, before: &[&str]) -> Vec<String> {
    let mut after = Vec::new();
    let mut old_cursor = 0;
    for hunk in &diff.hunks {
        let hunk_start = if hunk.old_range.count == 0 {
            hunk.old_range.start
        } else {
            hunk.old_range.start - 1
        };
        assert!(hunk_start >= old_cursor);
        after.extend(before[old_cursor..hunk_start].iter().map(|line| (*line).to_owned()));
        old_cursor = hunk_start;
        for line in &hunk.lines {
            match line.line_type {
                DiffLineType::Context | DiffLineType::Removed => {
                    assert_eq!(line.content, before[old_cursor]);
                    old_cursor += 1;
                }
                DiffLineType::Added => {}
            }
            if line.line_type != DiffLineType::Removed {
                after.push(line.content.clone());
            }
        }
    }
    after.extend(before[old_cursor..].iter().map(|line| (*line).to_owned()));
    after
}

#[test]
fn exhaustive_small_diffs_apply_cleanly_and_use_a_minimal_edit_script() {
    let options = DiffOptions { context_lines: 0 };
    for before_len in 0..=4 {
        for after_len in 0..=4 {
            for before_bits in 0..(1 << before_len) {
                for after_bits in 0..(1 << after_len) {
                    let before_text = binary_text(before_len, before_bits);
                    let after_text = binary_text(after_len, after_bits);
                    let before = before_text.lines().collect::<Vec<_>>();
                    let after = after_text.lines().collect::<Vec<_>>();
                    let diff = build_unified_diff(&before_text, &after_text, options);
                    let changed_rows = diff
                        .hunks
                        .iter()
                        .flat_map(|hunk| &hunk.lines)
                        .filter(|line| line.line_type != DiffLineType::Context)
                        .count();
                    let minimal_edits = before.len() + after.len() - 2 * lcs_length(&before, &after);

                    assert_eq!(
                        apply_diff(&diff, &before),
                        after,
                        "{before_text:?} -> {after_text:?}; {diff:#?}"
                    );
                    assert_eq!(changed_rows, minimal_edits, "{before_text:?} -> {after_text:?}");
                }
            }
        }
    }
}
