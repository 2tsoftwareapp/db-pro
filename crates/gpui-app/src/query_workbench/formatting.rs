use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{Context, IntoElement, Styled as _, Window};

use super::QueryWorkbench;

impl QueryWorkbench {
    pub(super) fn render_format_action(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let tooltip = if cfg!(target_os = "macos") {
            "Format SQL (⌘⇧F)"
        } else {
            "Format SQL (Ctrl+Shift+F)"
        };
        Button::new("format-query")
            .ghost()
            .small()
            .icon(Icon::new(LucideIcon::TextAlignStart).text_color(cx.theme().cyan))
            .when(!compact, |button| button.label("Format SQL"))
            .tooltip(tooltip)
            .disabled(self.active_tab().running_request.is_some())
            .on_click(cx.listener(|this, _, window, cx| {
                this.format_active_query(window, cx);
                cx.notify();
            }))
    }

    pub(crate) fn format_active_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_history() || self.active_tab().running_request.is_some() {
            return;
        }
        let driver = self.connection.driver.to_ascii_lowercase();
        let backslash_escapes = matches!(driver.as_str(), "mysql" | "sqlserver" | "mssql");
        let editor = self.active_tab().editor.clone();
        let changed = editor.update(cx, |state, cx| {
            let original = state.value().to_string();
            let selected = state.selected_range();
            let reversed = state.is_selection_reversed();
            let (formatted, range) = if selected.is_empty() {
                let cursor = state.cursor();
                let formatted = db_pro_core::domain::query::sql_format::format_sql(&original, backslash_escapes);
                let cursor = formatted_cursor(&original, cursor, &formatted);
                (formatted, cursor..cursor)
            } else {
                let replacement =
                    db_pro_core::domain::query::sql_format::format_sql(&original[selected.clone()], backslash_escapes);
                let mut formatted = String::with_capacity(original.len() + replacement.len());
                formatted.push_str(&original[..selected.start]);
                formatted.push_str(&replacement);
                formatted.push_str(&original[selected.end..]);
                let range = selected.start..selected.start + replacement.len();
                (formatted, range)
            };
            let changed = formatted != original;
            if changed {
                state.replace_all(formatted.clone(), window, cx);
                state.set_selected_range_with_direction(range.clone(), reversed, cx);
            }
            changed
        });
        self.active_tab_mut().status = if changed {
            "SQL formatted · undo available".to_owned()
        } else {
            "SQL is already formatted".to_owned()
        };
    }
}

fn formatted_cursor(original: &str, cursor: usize, formatted: &str) -> usize {
    let Some((word_start, word)) = word_at(original, cursor) else {
        return cursor.min(formatted.len());
    };
    let occurrence = word_ranges(original)
        .into_iter()
        .take_while(|(start, _)| *start < word_start)
        .filter(|(start, end)| original[*start..*end] == word)
        .count();
    word_ranges(formatted)
        .into_iter()
        .filter(|(start, end)| formatted[*start..*end] == word)
        .nth(occurrence)
        .map_or(formatted.len(), |(offset, _)| offset)
}

fn word_at(text: &str, cursor: usize) -> Option<(usize, String)> {
    let cursor = cursor.min(text.len());
    if !text.is_char_boundary(cursor) {
        return None;
    }
    let (start, end) = word_ranges(text)
        .into_iter()
        .find(|(start, end)| *start <= cursor && cursor <= *end)
        .or_else(|| word_ranges(text).into_iter().find(|(start, _)| *start > cursor))
        .or_else(|| word_ranges(text).into_iter().last())?;
    Some((start, text[start..end].to_owned()))
}

fn word_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut start = None;
    for (offset, character) in text.char_indices() {
        if character.is_alphanumeric() || character == '_' {
            start.get_or_insert(offset);
        } else if let Some(word_start) = start.take() {
            ranges.push((word_start, offset));
        }
    }
    if let Some(word_start) = start {
        ranges.push((word_start, text.len()));
    }
    ranges
}
