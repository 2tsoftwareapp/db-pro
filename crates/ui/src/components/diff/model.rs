use std::collections::HashSet;

pub const DEFAULT_DIFF_CONTEXT_LINES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineType {
    Context,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub line_type: DiffLineType,
    pub old_line_num: Option<usize>,
    pub new_line_num: Option<usize>,
    pub content: String,
}

impl DiffLine {
    pub fn context(old_num: usize, new_num: usize, content: impl Into<String>) -> Self {
        Self {
            line_type: DiffLineType::Context,
            old_line_num: Some(old_num),
            new_line_num: Some(new_num),
            content: content.into(),
        }
    }

    pub fn added(new_num: usize, content: impl Into<String>) -> Self {
        Self {
            line_type: DiffLineType::Added,
            old_line_num: None,
            new_line_num: Some(new_num),
            content: content.into(),
        }
    }

    pub fn removed(old_num: usize, content: impl Into<String>) -> Self {
        Self {
            line_type: DiffLineType::Removed,
            old_line_num: Some(old_num),
            new_line_num: None,
            content: content.into(),
        }
    }
}

/// Controls how many unchanged lines surround each change in a hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffOptions {
    pub context_lines: usize,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            context_lines: DEFAULT_DIFF_CONTEXT_LINES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffStatus {
    Current,
    /// The supplied base no longer matches the base the review was prepared against.
    StaleBase,
}

/// Inputs for a review patch bound to an exact base version.
#[derive(Debug, Clone, Copy)]
pub struct ReviewDiffInput<'a> {
    pub expected_base: &'a str,
    pub current_base: &'a str,
    pub proposed: &'a str,
}

/// A 1-based unified-diff range. An empty range starts at the preceding line,
/// or zero when its boundary is before the first line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRange {
    pub start: usize,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    pub old_range: LineRange,
    pub new_range: LineRange,
    pub lines: Vec<DiffLine>,
}

/// A deterministic line diff. Mapping vectors are indexed from zero and contain
/// 1-based line numbers; `None` marks a line with no unchanged counterpart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedDiff {
    pub status: DiffStatus,
    pub hunks: Vec<DiffHunk>,
    pub old_to_new: Vec<Option<usize>>,
    pub new_to_old: Vec<Option<usize>>,
}

/// Compares line contents, excluding line terminators. A final terminator does
/// not create an additional empty row.
pub fn build_unified_diff(before: &str, after: &str, options: DiffOptions) -> UnifiedDiff {
    let before = before.lines().collect::<Vec<_>>();
    let after = after.lines().collect::<Vec<_>>();
    let edits = diff_edits(&before, &after);
    let (old_to_new, new_to_old) = line_mappings(&before, &after, &edits);
    let hunks = build_hunks(&edits, options.context_lines);

    UnifiedDiff {
        status: DiffStatus::Current,
        hunks,
        old_to_new,
        new_to_old,
    }
}

/// Rejects a stale review explicitly instead of publishing a patch against the
/// wrong base. Stale results contain no hunks or line mappings.
pub fn build_review_diff(input: ReviewDiffInput<'_>, options: DiffOptions) -> UnifiedDiff {
    if input.expected_base != input.current_base {
        return UnifiedDiff {
            status: DiffStatus::StaleBase,
            hunks: Vec::new(),
            old_to_new: Vec::new(),
            new_to_old: Vec::new(),
        };
    }

    build_unified_diff(input.current_base, input.proposed, options)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Context,
    Removed,
    Added,
}

#[derive(Debug, Clone, Copy)]
struct DiffEdit<'a> {
    kind: EditKind,
    content: &'a str,
}

impl<'a> DiffEdit<'a> {
    fn context(content: &'a str) -> Self {
        Self {
            kind: EditKind::Context,
            content,
        }
    }

    fn removed(content: &'a str) -> Self {
        Self {
            kind: EditKind::Removed,
            content,
        }
    }

    fn added(content: &'a str) -> Self {
        Self {
            kind: EditKind::Added,
            content,
        }
    }
}

fn diff_edits<'a>(before: &[&'a str], after: &[&'a str]) -> Vec<DiffEdit<'a>> {
    let prefix_len = before.iter().zip(after).take_while(|(old, new)| old == new).count();
    let suffix_limit = before
        .len()
        .saturating_sub(prefix_len)
        .min(after.len().saturating_sub(prefix_len));
    let suffix_len = before[before.len() - suffix_limit..]
        .iter()
        .rev()
        .zip(after[after.len() - suffix_limit..].iter().rev())
        .take_while(|(old, new)| old == new)
        .count();
    let mut edits = before[..prefix_len]
        .iter()
        .map(|line| DiffEdit::context(line))
        .collect::<Vec<_>>();
    edits.extend(shortest_edits(
        &before[prefix_len..before.len() - suffix_len],
        &after[prefix_len..after.len() - suffix_len],
    ));
    edits.extend(
        before[before.len() - suffix_len..]
            .iter()
            .map(|line| DiffEdit::context(line)),
    );
    edits
}

fn shortest_edits<'a>(before: &[&'a str], after: &[&'a str]) -> Vec<DiffEdit<'a>> {
    if before.is_empty() {
        return after.iter().map(|line| DiffEdit::added(line)).collect();
    }
    if after.is_empty() {
        return before.iter().map(|line| DiffEdit::removed(line)).collect();
    }
    if before == after {
        return before.iter().map(|line| DiffEdit::context(line)).collect();
    }

    let after_lines = after.iter().copied().collect::<HashSet<_>>();
    if before.iter().all(|line| !after_lines.contains(line)) {
        return before
            .iter()
            .map(|line| DiffEdit::removed(line))
            .chain(after.iter().map(|line| DiffEdit::added(line)))
            .collect();
    }

    myers_edits(before, after)
}

/// Myers' shortest-edit search with a fixed tie-break: prefer moving down the
/// after side when both diagonal predecessors reach the same frontier.
fn myers_edits<'a>(before: &[&'a str], after: &[&'a str]) -> Vec<DiffEdit<'a>> {
    let max_distance = before.len() + after.len();
    let offset = max_distance as isize;
    let mut frontier = vec![0_isize; max_distance * 2 + 1];
    frontier[offset as usize + 1] = 0;
    let mut trace = Vec::with_capacity(max_distance + 1);

    for distance in 0..=max_distance {
        trace.push(frontier.clone());
        for diagonal in (-(distance as isize)..=(distance as isize)).step_by(2) {
            let mut old_index = next_frontier(&frontier, offset, distance as isize, diagonal) as usize;
            let mut new_index = (old_index as isize - diagonal) as usize;
            while old_index < before.len() && new_index < after.len() && before[old_index] == after[new_index] {
                old_index += 1;
                new_index += 1;
            }
            frontier[(offset + diagonal) as usize] = old_index as isize;
            if old_index == before.len() && new_index == after.len() {
                return backtrack(before, after, &trace, offset);
            }
        }
    }

    unreachable!("the Myers search must reach the end within the maximum edit distance");
}

fn next_frontier(frontier: &[isize], offset: isize, distance: isize, diagonal: isize) -> isize {
    if diagonal == -distance
        || (diagonal != distance
            && frontier[(offset + diagonal - 1) as usize] < frontier[(offset + diagonal + 1) as usize])
    {
        frontier[(offset + diagonal + 1) as usize]
    } else {
        frontier[(offset + diagonal - 1) as usize] + 1
    }
}

fn backtrack<'a>(before: &[&'a str], after: &[&'a str], trace: &[Vec<isize>], offset: isize) -> Vec<DiffEdit<'a>> {
    let mut old_index = before.len();
    let mut new_index = after.len();
    let mut reversed = Vec::with_capacity(before.len() + after.len());

    for distance in (0..trace.len()).rev() {
        if distance == 0 {
            while old_index > 0 && new_index > 0 {
                reversed.push(DiffEdit::context(before[old_index - 1]));
                old_index -= 1;
                new_index -= 1;
            }
            break;
        }

        let frontier = &trace[distance];
        let diagonal = old_index as isize - new_index as isize;
        let previous_diagonal = previous_diagonal(frontier, offset, distance as isize, diagonal);
        let previous_old = frontier[(offset + previous_diagonal) as usize] as usize;
        let previous_new = (previous_old as isize - previous_diagonal) as usize;
        while old_index > previous_old && new_index > previous_new {
            reversed.push(DiffEdit::context(before[old_index - 1]));
            old_index -= 1;
            new_index -= 1;
        }
        if old_index == previous_old {
            reversed.push(DiffEdit::added(after[new_index - 1]));
            new_index -= 1;
        } else {
            reversed.push(DiffEdit::removed(before[old_index - 1]));
            old_index -= 1;
        }
    }

    debug_assert_eq!(old_index, 0);
    debug_assert_eq!(new_index, 0);
    reversed.reverse();
    reversed
}

fn previous_diagonal(frontier: &[isize], offset: isize, distance: isize, diagonal: isize) -> isize {
    if diagonal == -distance
        || (diagonal != distance
            && frontier[(offset + diagonal - 1) as usize] < frontier[(offset + diagonal + 1) as usize])
    {
        diagonal + 1
    } else {
        diagonal - 1
    }
}

fn line_mappings(before: &[&str], after: &[&str], edits: &[DiffEdit<'_>]) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
    let mut old_to_new = vec![None; before.len()];
    let mut new_to_old = vec![None; after.len()];
    let (mut old_line, mut new_line) = (1, 1);
    for edit in edits {
        match edit.kind {
            EditKind::Context => {
                old_to_new[old_line - 1] = Some(new_line);
                new_to_old[new_line - 1] = Some(old_line);
                old_line += 1;
                new_line += 1;
            }
            EditKind::Removed => old_line += 1,
            EditKind::Added => new_line += 1,
        }
    }
    (old_to_new, new_to_old)
}

fn build_hunks(edits: &[DiffEdit<'_>], context_lines: usize) -> Vec<DiffHunk> {
    let mut hunks = Vec::new();
    let (mut old_line, mut new_line, mut edit_cursor) = (1, 1, 0);
    for (start, end) in hunk_windows(edits, context_lines) {
        while edit_cursor < start {
            advance_positions(edits[edit_cursor], &mut old_line, &mut new_line);
            edit_cursor += 1;
        }
        let (old_start, new_start) = (old_line, new_line);
        let lines = edits[start..end]
            .iter()
            .map(|edit| {
                let line = render_line(edit, old_line, new_line);
                advance_positions(*edit, &mut old_line, &mut new_line);
                line
            })
            .collect();
        let (old_count, new_count) = (old_line - old_start, new_line - new_start);
        hunks.push(DiffHunk {
            old_range: LineRange {
                start: if old_count == 0 { old_start - 1 } else { old_start },
                count: old_count,
            },
            new_range: LineRange {
                start: if new_count == 0 { new_start - 1 } else { new_start },
                count: new_count,
            },
            lines,
        });
        edit_cursor = end;
    }
    hunks
}

fn hunk_windows(edits: &[DiffEdit<'_>], context_lines: usize) -> Vec<(usize, usize)> {
    let mut windows = Vec::new();
    let (mut start, mut end, mut has_window) = (0, 0, false);
    for (index, edit) in edits.iter().enumerate() {
        if edit.kind == EditKind::Context {
            continue;
        }
        let window_start = index.saturating_sub(context_lines);
        let window_end = index.saturating_add(context_lines).saturating_add(1).min(edits.len());
        if !has_window {
            (start, end, has_window) = (window_start, window_end, true);
        } else if window_start <= end {
            end = end.max(window_end);
        } else {
            windows.push((start, end));
            (start, end) = (window_start, window_end);
        }
    }
    if has_window {
        windows.push((start, end));
    }
    windows
}

fn render_line(edit: &DiffEdit<'_>, old_line: usize, new_line: usize) -> DiffLine {
    match edit.kind {
        EditKind::Context => DiffLine::context(old_line, new_line, edit.content),
        EditKind::Removed => DiffLine::removed(old_line, edit.content),
        EditKind::Added => DiffLine::added(new_line, edit.content),
    }
}

fn advance_positions(edit: DiffEdit<'_>, old_line: &mut usize, new_line: &mut usize) {
    match edit.kind {
        EditKind::Context => {
            *old_line += 1;
            *new_line += 1;
        }
        EditKind::Removed => *old_line += 1,
        EditKind::Added => *new_line += 1,
    }
}

#[cfg(test)]
#[path = "tests/model_tests.rs"]
mod tests;
