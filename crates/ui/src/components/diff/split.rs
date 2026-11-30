use super::model::{DiffHunk, DiffLine, DiffLineType, UnifiedDiff};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitDiffRow {
    pub hunk_index: usize,
    pub old: Option<DiffLine>,
    pub new: Option<DiffLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitDiff {
    pub rows: Vec<SplitDiffRow>,
    pub hunk_row_starts: Vec<usize>,
}

pub fn build_split_diff(diff: &UnifiedDiff) -> SplitDiff {
    let mut split = SplitDiff {
        rows: Vec::new(),
        hunk_row_starts: Vec::with_capacity(diff.hunks.len()),
    };

    for (hunk_index, hunk) in diff.hunks.iter().enumerate() {
        split.hunk_row_starts.push(split.rows.len());
        push_hunk_rows(&mut split.rows, hunk_index, hunk);
    }

    split
}

fn push_hunk_rows(rows: &mut Vec<SplitDiffRow>, hunk_index: usize, hunk: &DiffHunk) {
    let mut removed = Vec::new();
    let mut added = Vec::new();

    for line in &hunk.lines {
        match line.line_type {
            DiffLineType::Context => {
                push_change_rows(rows, hunk_index, &mut removed, &mut added);
                rows.push(SplitDiffRow {
                    hunk_index,
                    old: Some(line.clone()),
                    new: Some(line.clone()),
                });
            }
            DiffLineType::Removed => removed.push(line.clone()),
            DiffLineType::Added => added.push(line.clone()),
        }
    }

    push_change_rows(rows, hunk_index, &mut removed, &mut added);
}

fn push_change_rows(
    rows: &mut Vec<SplitDiffRow>,
    hunk_index: usize,
    removed: &mut Vec<DiffLine>,
    added: &mut Vec<DiffLine>,
) {
    let row_count = removed.len().max(added.len());
    for index in 0..row_count {
        rows.push(SplitDiffRow {
            hunk_index,
            old: removed.get(index).cloned(),
            new: added.get(index).cloned(),
        });
    }
    removed.clear();
    added.clear();
}

#[cfg(test)]
#[path = "tests/split_tests.rs"]
mod tests;
