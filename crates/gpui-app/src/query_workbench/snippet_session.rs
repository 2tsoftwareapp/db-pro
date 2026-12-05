//! Tab-stop and mirrored-placeholder state machine for SQL snippets.
//!
//! `${1:table_name}` is an editor tab stop. Bare `$1` stays a PostgreSQL parameter.
//! Stops sharing an index are mirrors: editing one rewrites the others.

use std::ops::Range;

use gpui_kit::component::input::EditorState;
use gpui_kit::{Context, Window};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Stop {
    index: u16,
    start: usize,
    end: usize,
}

/// Result of advancing or retreating within a [`SnippetSession`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SnippetMove {
    Select(usize, usize),
    Finished,
}

/// Result of reporting a primary document edit to [`SnippetSession::apply_text_change`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SnippetEditResult {
    /// `false` when the edit fell outside the active tab stop and ended the session.
    pub(crate) active: bool,
    /// Disjoint `(range, replacement)` edits (sorted descending by `range.start`) for mirrored stops.
    pub(crate) mirror_replacements: Vec<(Range<usize>, String)>,
}

/// Pure-Rust state machine tracking snippet tab stops and mirrored placeholders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SnippetSession {
    stops: Vec<Stop>,
    /// Tab order. `$0` is last; positive stop indices are sorted ascending.
    order: Vec<u16>,
    active: usize,
    finished: bool,
}

impl SnippetSession {
    /// Expands a snippet template into plain SQL and an optional active session.
    ///
    /// Stop byte ranges are relative to the returned text. Returns `None` when no
    /// `${...}` tab stops exist in `template`.
    pub(crate) fn expand(template: &str) -> (String, Option<Self>) {
        let mut out = String::with_capacity(template.len());
        let mut stops = Vec::new();
        parse_template(template, &mut out, &mut stops);

        if stops.is_empty() {
            return (out, None);
        }

        let order = build_stop_order(&stops);
        (
            out,
            Some(Self {
                stops,
                order,
                active: 0,
                finished: false,
            }),
        )
    }

    /// Shifts every stop byte offset forward by `delta` (e.g. insertion offset in the editor).
    pub(crate) fn translate(&mut self, delta: usize) {
        for stop in &mut self.stops {
            stop.start = stop.start.saturating_add(delta);
            stop.end = stop.end.saturating_add(delta);
        }
    }

    /// Returns `true` while the snippet session has not finished or been exited.
    pub(crate) fn is_active(&self) -> bool {
        !self.finished && self.active < self.order.len()
    }

    /// Ends the snippet session immediately.
    pub(crate) fn exit(&mut self) {
        self.finished = true;
    }

    /// Returns the active stop index (e.g. `1` for `${1:...}`, `0` for `${0}`).
    pub(crate) fn active_index(&self) -> Option<u16> {
        if self.finished {
            return None;
        }
        self.order.get(self.active).copied()
    }

    /// Returns the primary `(start, end)` byte range of the active tab stop.
    pub(crate) fn active_range(&self) -> Option<(usize, usize)> {
        let index = self.active_index()?;
        self.stops
            .iter()
            .find(|stop| stop.index == index)
            .map(|stop| (stop.start, stop.end))
    }

    /// Returns all `(start, end)` byte ranges belonging to the active tab stop (primary + mirrors).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn active_stop_ranges(&self) -> Vec<(usize, usize)> {
        let Some(index) = self.active_index() else {
            return Vec::new();
        };
        self.stops
            .iter()
            .filter(|stop| stop.index == index)
            .map(|stop| (stop.start, stop.end))
            .collect()
    }

    /// Returns `true` when `offset` sits inside any stop range for the active index.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn contains_cursor(&self, offset: usize) -> bool {
        self.active_stop_ranges()
            .into_iter()
            .any(|(start, end)| offset >= start && offset <= end)
    }

    /// Advances to the next tab stop, or finishes the session after the last stop.
    pub(crate) fn advance_tab(&mut self) -> SnippetMove {
        self.move_by(1)
    }

    /// Retreats to the previous tab stop (clamped at the first stop while active).
    pub(crate) fn retreat_shift_tab(&mut self) -> SnippetMove {
        self.move_by(-1)
    }

    /// Moves the active stop by `delta` (`> 0` forward, `<= 0` backward).
    pub(crate) fn move_by(&mut self, delta: i32) -> SnippetMove {
        if !self.is_active() || self.order.is_empty() {
            self.finished = true;
            return SnippetMove::Finished;
        }
        if delta > 0 {
            if self.active + 1 >= self.order.len() {
                self.finished = true;
                return SnippetMove::Finished;
            }
            self.active += 1;
        } else if self.active > 0 {
            self.active -= 1;
        }
        self.active_range()
            .map(|(start, end)| SnippetMove::Select(start, end))
            .unwrap_or(SnippetMove::Finished)
    }

    /// Updates stop offsets after a primary edit `[edit_start..old_end]` -> `[edit_start..new_end]`
    /// against the post-edit `document` and returns mirror replacements to apply.
    pub(crate) fn apply_text_change(
        &mut self,
        edit_start: usize,
        old_end: usize,
        new_end: usize,
        document: &str,
    ) -> SnippetEditResult {
        if !self.is_active() {
            return exited_edit_result();
        }
        let Some(active_index) = self.active_index() else {
            self.finished = true;
            return exited_edit_result();
        };
        let Some(edited_stop) = self.find_edited_active_stop(active_index, edit_start, old_end) else {
            self.finished = true;
            return exited_edit_result();
        };

        self.shift_edit(edit_start..old_end, new_end, Some(edited_stop.start));

        let Some((active_start, active_end)) = self.find_stop_after_shift(active_index, edited_stop.start) else {
            self.finished = true;
            return exited_edit_result();
        };
        let Some(new_text) = document.get(active_start..active_end).map(str::to_owned) else {
            self.finished = true;
            return exited_edit_result();
        };

        let mirror_replacements = self.collect_mirror_replacements(active_index, active_start, document, &new_text);
        SnippetEditResult {
            active: true,
            mirror_replacements,
        }
    }

    /// Pure-string helper that applies an edit to `text` and rewrites any mirrored stops.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn apply_to_string(
        &mut self,
        edit_start: usize,
        old_end: usize,
        replacement: &str,
        text: &mut String,
    ) -> bool {
        if edit_start > old_end || old_end > text.len() {
            self.finished = true;
            return false;
        }
        text.replace_range(edit_start..old_end, replacement);
        let result = self.apply_text_change(edit_start, old_end, edit_start + replacement.len(), text);
        if !result.active {
            return false;
        }
        for (range, mirror_text) in result.mirror_replacements {
            if range.start <= range.end && range.end <= text.len() {
                text.replace_range(range, &mirror_text);
            }
        }
        true
    }

    fn find_edited_active_stop(&self, active_index: u16, edit_start: usize, old_end: usize) -> Option<Stop> {
        self.stops
            .iter()
            .find(|stop| stop.index == active_index && stop.start <= edit_start && stop.end >= old_end)
            .cloned()
    }

    fn find_stop_after_shift(&self, active_index: u16, start: usize) -> Option<(usize, usize)> {
        self.stops
            .iter()
            .find(|stop| stop.index == active_index && stop.start == start)
            .map(|stop| (stop.start, stop.end))
    }

    fn collect_mirror_replacements(
        &mut self,
        active_index: u16,
        active_start: usize,
        document: &str,
        new_text: &str,
    ) -> Vec<(Range<usize>, String)> {
        let mut mirrors: Vec<usize> = self
            .stops
            .iter()
            .enumerate()
            .filter(|(_, stop)| stop.index == active_index && stop.start != active_start)
            .map(|(idx, _)| idx)
            .collect();
        mirrors.sort_by(|&left, &right| self.stops[right].start.cmp(&self.stops[left].start));

        let mut replacements = Vec::new();
        for idx in mirrors {
            let (mirror_start, mirror_end) = (self.stops[idx].start, self.stops[idx].end);
            if document.get(mirror_start..mirror_end) == Some(new_text) {
                continue;
            }
            replacements.push((mirror_start..mirror_end, new_text.to_owned()));
            self.shift_edit(
                mirror_start..mirror_end,
                mirror_start + new_text.len(),
                Some(mirror_start),
            );
        }
        replacements
    }

    fn shift_edit(&mut self, edited: Range<usize>, new_end: usize, edited_start: Option<usize>) {
        let delta = new_end as isize - edited.end as isize;
        for stop in &mut self.stops {
            if edited_start == Some(stop.start) && stop.start <= edited.start && stop.end >= edited.end {
                stop.end = add_offset(stop.end, delta);
            } else if stop.start >= edited.end {
                stop.start = add_offset(stop.start, delta);
                stop.end = add_offset(stop.end, delta);
            } else if stop.end > edited.start && stop.start < edited.end {
                stop.end = add_offset(stop.end, delta);
            }
        }
    }
}

/// Inserts an expanded `template` at `editor`'s active selection and selects the first stop.
pub(crate) fn insert_snippet(
    editor: &mut EditorState,
    template: &str,
    window: &mut Window,
    cx: &mut Context<EditorState>,
) -> Option<SnippetSession> {
    let insert_at = editor.selected_range().start;
    let (expanded, session) = SnippetSession::expand(template);
    editor.replace(expanded, window, cx);

    let mut session = session?;
    session.translate(insert_at);
    if let Some((start, end)) = session.active_range() {
        editor.set_selected_range(start..end, cx);
    }
    Some(session)
}

/// Applies mirrored stop replacements returned by [`SnippetSession::apply_text_change`] to `editor`.
pub(crate) fn apply_mirror_replacements(
    editor: &mut EditorState,
    edit: &SnippetEditResult,
    window: &mut Window,
    cx: &mut Context<EditorState>,
) {
    if edit.mirror_replacements.is_empty() {
        return;
    }
    let saved_selection = editor.selected_range();
    let mut shifted_selection = saved_selection.clone();

    for (range, replacement) in &edit.mirror_replacements {
        let delta = replacement.len() as isize - (range.end.saturating_sub(range.start)) as isize;
        if range.end <= shifted_selection.start {
            shifted_selection.start = add_offset(shifted_selection.start, delta);
            shifted_selection.end = add_offset(shifted_selection.end, delta);
        }
        editor.set_selected_range(range.clone(), cx);
        editor.replace(replacement.clone(), window, cx);
    }

    editor.set_selected_range(shifted_selection, cx);
}

fn exited_edit_result() -> SnippetEditResult {
    SnippetEditResult {
        active: false,
        mirror_replacements: Vec::new(),
    }
}

fn parse_template(template: &str, out: &mut String, stops: &mut Vec<Stop>) {
    let bytes = template.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'$' {
            let Some(ch) = template[index..].chars().next() else {
                break;
            };
            out.push(ch);
            index += ch.len_utf8();
            continue;
        }
        if let Some((stop_index, placeholder, next)) = parse_braced_stop(template, index) {
            let start = out.len();
            out.push_str(placeholder);
            stops.push(Stop {
                index: stop_index,
                start,
                end: out.len(),
            });
            index = next;
        } else if let Some(next) = parse_sql_parameter(template, index) {
            out.push_str(&template[index..next]);
            index = next;
        } else {
            out.push('$');
            index += 1;
        }
    }
}

fn build_stop_order(stops: &[Stop]) -> Vec<u16> {
    let mut order: Vec<u16> = stops
        .iter()
        .map(|stop| stop.index)
        .filter(|index| *index != 0)
        .collect();
    order.sort_unstable();
    order.dedup();
    if stops.iter().any(|stop| stop.index == 0) {
        order.push(0);
    }
    order
}

fn add_offset(offset: usize, delta: isize) -> usize {
    if delta >= 0 {
        offset.saturating_add(delta as usize)
    } else {
        offset.saturating_sub((-delta) as usize)
    }
}

/// Parses `${1:name}` or `${0}` into `(index, placeholder, next_byte_offset)`.
fn parse_braced_stop(template: &str, dollar: usize) -> Option<(u16, &str, usize)> {
    let body = template.get(dollar + 1..)?.strip_prefix('{')?;
    let digits = body.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let index: u16 = body[..digits].parse().ok()?;
    let after_digits = &body[digits..];
    if after_digits.starts_with('}') {
        return Some((index, "", dollar + 2 + digits + 1));
    }
    let placeholder = after_digits.strip_prefix(':')?;
    let close = placeholder.find('}')?;
    Some((index, &placeholder[..close], dollar + 2 + digits + 1 + close + 1))
}

/// Parses bare `$1` / `$2` SQL parameters without treating them as snippet tab stops.
fn parse_sql_parameter(template: &str, dollar: usize) -> Option<usize> {
    let rest = template.get(dollar + 1..)?;
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    (digits > 0).then_some(dollar + 1 + digits)
}

#[cfg(test)]
#[path = "tests/snippet_session_tests.rs"]
mod tests;
