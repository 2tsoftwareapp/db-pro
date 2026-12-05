//! SQL `-- ` line-comment toggling for multi-line SQL selections and [`EditorState`].

use gpui_kit::component::input::EditorState;
use gpui_kit::{Context, Window};

/// Result of toggling `-- ` line comments on a SQL buffer and selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommentEditResult {
    pub(crate) new_text: String,
    pub(crate) new_sel_start: usize,
    pub(crate) new_sel_end: usize,
    pub(crate) changed: bool,
}

#[derive(Debug, Clone, Copy)]
struct LineEdit {
    offset: usize,
    removed_len: usize,
    delta: isize,
}

/// Toggles `-- ` line comments across all lines touched by `[sel_start..sel_end]`.
///
/// Blank lines inside the touched range are left untouched. When every non-empty
/// touched line already begins with `--` (after leading whitespace), `-- ` / `--`
/// is removed; otherwise `-- ` is inserted after each non-empty line's indentation.
pub(crate) fn toggle_sql_line_comments(text: &str, sel_start: usize, sel_end: usize) -> CommentEditResult {
    let raw_start = floor_char_boundary(text, sel_start.min(sel_end).min(text.len()));
    let raw_end = floor_char_boundary(text, sel_start.max(sel_end).min(text.len()));
    let (block_start, block_end) = touched_line_byte_bounds(text, raw_start, raw_end);
    let block = &text[block_start..block_end];

    let has_non_empty = block.split('\n').any(|line| !strip_cr(line).trim().is_empty());
    if !has_non_empty {
        return CommentEditResult {
            new_text: text.to_owned(),
            new_sel_start: raw_start,
            new_sel_end: raw_end,
            changed: false,
        };
    }

    let uncomment = should_uncomment(block);
    let (toggled_block, edits) = rewrite_block(block, block_start, uncomment);
    if toggled_block == block {
        return CommentEditResult {
            new_text: text.to_owned(),
            new_sel_start: raw_start,
            new_sel_end: raw_end,
            changed: false,
        };
    }

    let mut new_text = String::with_capacity(text.len() - block.len() + toggled_block.len());
    new_text.push_str(&text[..block_start]);
    new_text.push_str(&toggled_block);
    new_text.push_str(&text[block_end..]);

    let (new_sel_start, new_sel_end) = adjust_selection(raw_start, raw_end, &edits);
    CommentEditResult {
        new_text,
        new_sel_start,
        new_sel_end,
        changed: true,
    }
}

/// Applies [`toggle_sql_line_comments`] to `state`, preserving undo history and selection.
pub(crate) fn apply_toggle_comment(
    state: &mut EditorState,
    window: &mut Window,
    cx: &mut Context<EditorState>,
) -> bool {
    let original = state.value();
    let sel = state.selected_range();
    let reversed = state.is_selection_reversed();

    let result = toggle_sql_line_comments(original.as_ref(), sel.start, sel.end);
    if !result.changed {
        return false;
    }

    let (old_range, replacement) = minimal_char_diff(original.as_ref(), &result.new_text);
    state.set_selected_range(old_range, cx);
    state.replace(replacement.to_owned(), window, cx);
    state.set_selected_range_with_direction(result.new_sel_start..result.new_sel_end, reversed, cx);
    true
}

fn touched_line_byte_bounds(text: &str, sel_start: usize, sel_end: usize) -> (usize, usize) {
    let block_start = text[..sel_start].rfind('\n').map_or(0, |idx| idx + 1);
    let effective_end = if sel_end > sel_start && text.as_bytes().get(sel_end - 1) == Some(&b'\n') {
        sel_end - 1
    } else {
        sel_end
    };
    let tail_start = effective_end.max(block_start);
    let block_end = text[tail_start..].find('\n').map_or(text.len(), |rel| tail_start + rel);
    (block_start, block_end)
}

fn should_uncomment(block: &str) -> bool {
    block
        .split('\n')
        .map(strip_cr)
        .filter(|line| !line.trim().is_empty())
        .all(|line| line.trim_start().starts_with("--"))
}

fn rewrite_block(block: &str, base_offset: usize, uncomment: bool) -> (String, Vec<LineEdit>) {
    let mut out = String::with_capacity(block.len() + 16);
    let mut edits = Vec::new();
    let mut cursor = 0usize;

    for raw_line in block.split('\n') {
        if cursor > 0 {
            out.push('\n');
        }
        let line_offset = base_offset + cursor;
        cursor += raw_line.len() + 1;

        let (body, has_cr) = split_cr(raw_line);
        if body.trim().is_empty() {
            out.push_str(raw_line);
            continue;
        }
        let indent = body.len() - body.trim_start().len();
        if uncomment {
            let removed = uncomment_prefix_len(&body[indent..]);
            out.push_str(&body[..indent]);
            out.push_str(&body[indent + removed..]);
            edits.push(LineEdit {
                offset: line_offset + indent,
                removed_len: removed,
                delta: -(removed as isize),
            });
        } else {
            out.push_str(&body[..indent]);
            out.push_str("-- ");
            out.push_str(&body[indent..]);
            edits.push(LineEdit {
                offset: line_offset + indent,
                removed_len: 0,
                delta: 3,
            });
        }
        if has_cr {
            out.push('\r');
        }
    }

    (out, edits)
}

fn uncomment_prefix_len(trimmed: &str) -> usize {
    if trimmed.starts_with("-- ") {
        3
    } else if trimmed.starts_with("--") {
        2
    } else {
        0
    }
}

fn adjust_selection(sel_start: usize, sel_end: usize, edits: &[LineEdit]) -> (usize, usize) {
    if sel_start == sel_end {
        let pos = adjust_offset(sel_start, edits, true);
        return (pos, pos);
    }
    let new_start = adjust_offset(sel_start, edits, false);
    let new_end = adjust_offset(sel_end, edits, true);
    (new_start, new_end.max(new_start))
}

fn adjust_offset(offset: usize, edits: &[LineEdit], shift_at_insert_boundary: bool) -> usize {
    let mut shifted = offset as isize;
    for edit in edits {
        if edit.delta >= 0 {
            let should_shift = if shift_at_insert_boundary {
                offset >= edit.offset
            } else {
                offset > edit.offset
            };
            if should_shift {
                shifted += edit.delta;
            }
        } else {
            let remove_end = edit.offset + edit.removed_len;
            if offset >= remove_end {
                shifted += edit.delta;
            } else if offset > edit.offset {
                shifted -= (offset - edit.offset) as isize;
            }
        }
    }
    shifted.max(0) as usize
}

fn minimal_char_diff<'a>(old_text: &str, new_text: &'a str) -> (std::ops::Range<usize>, &'a str) {
    let mut prefix = old_text
        .bytes()
        .zip(new_text.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while prefix > 0 && (!old_text.is_char_boundary(prefix) || !new_text.is_char_boundary(prefix)) {
        prefix -= 1;
    }

    let mut suffix = old_text[prefix..]
        .bytes()
        .rev()
        .zip(new_text[prefix..].bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    while suffix > 0
        && (!old_text.is_char_boundary(old_text.len() - suffix) || !new_text.is_char_boundary(new_text.len() - suffix))
    {
        suffix -= 1;
    }

    let old_end = old_text.len() - suffix;
    let new_end = new_text.len() - suffix;
    (prefix..old_end, &new_text[prefix..new_end])
}

fn strip_cr(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

fn split_cr(line: &str) -> (&str, bool) {
    match line.strip_suffix('\r') {
        Some(body) => (body, true),
        None => (line, false),
    }
}

fn floor_char_boundary(text: &str, offset: usize) -> usize {
    let mut pos = offset.min(text.len());
    while pos > 0 && !text.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

#[cfg(test)]
#[path = "tests/comment_tests.rs"]
mod tests;
