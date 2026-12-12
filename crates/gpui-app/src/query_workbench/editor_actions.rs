use std::ops::Range;

pub(super) fn toggle_block_comment(text: &str, selection: Range<usize>) -> (String, Range<usize>) {
    let selected = &text[selection.clone()];
    if selected.starts_with("/*") && selected.ends_with("*/") && selected.len() >= 4 {
        let inner = &selected[2..selected.len() - 2];
        let mut result = String::with_capacity(text.len() - 4);
        result.push_str(&text[..selection.start]);
        result.push_str(inner);
        result.push_str(&text[selection.end..]);
        return (result, selection.start..selection.end - 4);
    }

    let mut result = String::with_capacity(text.len() + 4);
    result.push_str(&text[..selection.start]);
    result.push_str("/*");
    result.push_str(selected);
    result.push_str("*/");
    result.push_str(&text[selection.end..]);
    (result, selection.start + 2..selection.end + 2)
}

pub(super) fn duplicate(text: &str, selection: Range<usize>) -> (String, Range<usize>) {
    if selection.start != selection.end {
        let selected = &text[selection.clone()];
        let mut result = String::with_capacity(text.len() + selected.len());
        result.push_str(&text[..selection.end]);
        result.push_str(selected);
        result.push_str(&text[selection.end..]);
        let new_selection = selection.end..selection.end + selected.len();
        return (result, new_selection);
    }

    let (line_start, line_end) = line_span_at(text, selection.start);
    let line = &text[line_start..line_end];
    let insertion = if line_end == text.len() && !line.ends_with('\n') {
        format!("\n{line}")
    } else {
        line.to_owned()
    };
    let insertion_start = if insertion.starts_with('\n') {
        line_end + 1
    } else {
        line_end
    };
    let mut result = String::with_capacity(text.len() + insertion.len());
    result.push_str(&text[..line_end]);
    result.push_str(&insertion);
    result.push_str(&text[line_end..]);
    (result, insertion_start..insertion_start + line.len())
}

pub(super) fn move_lines(text: &str, selection: Range<usize>, down: bool) -> (String, Range<usize>) {
    let starts = line_starts(text);
    let start_line = line_index_at(&starts, selection.start);
    let end_offset = if selection.start == selection.end {
        selection.end
    } else {
        selection.end - 1
    };
    let end_line = line_index_at(&starts, end_offset);
    let block_start = starts[start_line];
    let block_end = starts.get(end_line + 1).copied().unwrap_or(text.len());

    if down {
        let Some(next_end) = starts
            .get(end_line + 2)
            .copied()
            .or_else(|| (block_end < text.len()).then_some(text.len()))
        else {
            return (text.to_owned(), selection);
        };
        if block_end >= text.len() {
            return (text.to_owned(), selection);
        }
        let next_len = next_end - block_end;
        let next = &text[block_end..next_end];
        let block = &text[block_start..block_end];
        let block_shift = next_len + usize::from(!next.ends_with('\n'));
        let mut result = String::with_capacity(text.len());
        result.push_str(&text[..block_start]);
        result.push_str(next.strip_suffix('\n').unwrap_or(next));
        result.push('\n');
        result.push_str(block.strip_suffix('\n').unwrap_or(block));
        if next.ends_with('\n') {
            result.push('\n');
        }
        result.push_str(&text[next_end..]);
        return (result, selection.start + block_shift..selection.end + block_shift);
    }

    if start_line == 0 {
        return (text.to_owned(), selection);
    }
    let previous_start = starts[start_line - 1];
    let previous_len = block_start - previous_start;
    let previous = &text[previous_start..block_start];
    let block = &text[block_start..block_end];
    let mut result = String::with_capacity(text.len());
    result.push_str(&text[..previous_start]);
    result.push_str(block.strip_suffix('\n').unwrap_or(block));
    result.push('\n');
    result.push_str(previous.strip_suffix('\n').unwrap_or(previous));
    if block.ends_with('\n') {
        result.push('\n');
    }
    result.push_str(&text[block_end..]);
    (result, selection.start - previous_len..selection.end - previous_len)
}

pub(super) fn change_case(text: &str, selection: Range<usize>, uppercase: bool) -> (String, Range<usize>) {
    let selected = &text[selection.clone()];
    let converted = if uppercase {
        selected.to_uppercase()
    } else {
        selected.to_lowercase()
    };
    let new_end = selection.start + converted.len();
    let mut result = String::with_capacity(text.len() - selected.len() + converted.len());
    result.push_str(&text[..selection.start]);
    result.push_str(&converted);
    result.push_str(&text[selection.end..]);
    (result, selection.start..new_end)
}

fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(index, _)| index + 1))
        .collect()
}

/// Tab right after a word that ends its line completes the word instead of indenting:
/// spaces appended to the end of a line are never what the user meant there.
pub(super) fn tab_completes_word(text: &str, cursor: usize) -> bool {
    let Some(before) = text.get(..cursor) else {
        return false;
    };
    let after_word = before
        .chars()
        .next_back()
        .is_some_and(|ch| ch.is_alphanumeric() || ch == '_');
    let rest_of_line = text[cursor..].split('\n').next().unwrap_or_default();
    after_word && rest_of_line.trim().is_empty()
}

fn line_index_at(starts: &[usize], offset: usize) -> usize {
    starts.partition_point(|&start| start <= offset).saturating_sub(1)
}

fn line_span_at(text: &str, offset: usize) -> (usize, usize) {
    let start = text[..offset].rfind('\n').map_or(0, |index| index + 1);
    let end = text[offset..].find('\n').map_or(text.len(), |index| offset + index + 1);
    (start, end)
}

#[cfg(test)]
#[path = "tests/editor_actions_tests.rs"]
mod tests;
