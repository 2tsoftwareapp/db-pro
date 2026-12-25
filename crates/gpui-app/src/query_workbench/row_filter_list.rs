//! The suggestion popup under the grid's WHERE and ORDER BY boxes.

use gpui_kit::component::{
    input::InputState,
    list::{ListDelegate, ListItem, ListState},
    ActiveTheme as _, Icon, IndexPath, Sizable as _,
};
use gpui_kit::{div, App, Context, Entity, IntoElement, ParentElement as _, Styled as _, Task, Window};

use super::row_filter::{ColumnKind, FilterColumn, FilterSchema};
use super::row_filter_suggest::{suggest_order, suggest_where, Suggestion};
use crate::app::tokens;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FilterBox {
    Where,
    OrderBy,
}

pub(super) struct FilterSuggestions {
    filter_box: FilterBox,
    input: Entity<InputState>,
    schema: FilterSchema,
    table: String,
    found: Vec<Suggestion>,
    typed: String,
    selected: Option<IndexPath>,
}

impl FilterSuggestions {
    pub(super) fn new(filter_box: FilterBox, input: Entity<InputState>, schema: FilterSchema, table: String) -> Self {
        Self {
            filter_box,
            input,
            schema,
            table,
            found: Vec::new(),
            typed: String::new(),
            selected: None,
        }
    }

    pub(super) fn set_schema(&mut self, schema: FilterSchema) {
        self.schema = schema;
    }

    fn accept(&self, suggestion: &Suggestion, window: &mut Window, cx: &mut Context<ListState<Self>>) {
        self.input.update(cx, |input, cx| {
            let text = input.value().to_string();
            let (Some(before), Some(after)) =
                (text.get(..suggestion.replace.start), text.get(suggestion.replace.end..))
            else {
                return;
            };
            let written = format!("{before}{}", suggestion.text);
            let caret = written.chars().count() - suggestion.caret_back;
            input.set_value(format!("{written}{after}"), window, cx);
            let column = u32::try_from(caret).unwrap_or(u32::MAX);
            input.set_cursor_position(gpui_kit::component::input::Position::new(0, column), window, cx);
        });
    }
}

impl ListDelegate for FilterSuggestions {
    type Item = ListItem;

    fn perform_search(&mut self, _: &str, _: &mut Window, cx: &mut Context<ListState<Self>>) -> Task<()> {
        let input = self.input.read(cx);
        let (text, caret) = (input.value().to_string(), input.cursor());
        self.found = match self.filter_box {
            FilterBox::Where => suggest_where(&self.schema, &text, caret),
            FilterBox::OrderBy => suggest_order(&self.schema, &text, caret),
        };
        self.typed = self
            .found
            .first()
            .and_then(|suggestion| text.get(suggestion.replace.start..caret))
            .unwrap_or_default()
            .to_owned();
        self.selected = None;
        Task::ready(())
    }

    fn items_count(&self, _: usize, _: &App) -> usize {
        self.found.len()
    }

    fn render_item(
        &mut self,
        index: IndexPath,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let suggestion = self.found.get(index.row)?;
        let (icon, color) = detail_look(&suggestion.detail, cx);
        let mono = cx.theme().mono_font_family.clone();
        Some(
            ListItem::new(("filter-suggestion", index.row))
                .selected(self.selected == Some(index))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .font_family(mono)
                        .text_size(tokens::text_caption())
                        .child(Icon::new(icon).xsmall().text_color(color))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(cx.theme().foreground)
                                .child(suggestion.text.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(color)
                                .child(suggestion.detail.to_lowercase()),
                        ),
                ),
        )
    }

    fn render_section_header(
        &mut self,
        _: usize,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<impl IntoElement> {
        let title = if self.typed.is_empty() {
            "Suggestions".to_owned()
        } else {
            format!("Suggestions matching \"{}\"", self.typed)
        };
        Some(hint_line(cx).child(title))
    }

    fn render_section_footer(
        &mut self,
        _: usize,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<impl IntoElement> {
        Some(
            hint_line(cx)
                .justify_between()
                .child("↑↓ Navigate · ↵ Insert · Esc Close")
                .child(self.table.clone()),
        )
    }

    fn set_selected_index(&mut self, index: Option<IndexPath>, _: &mut Window, cx: &mut Context<ListState<Self>>) {
        self.selected = index;
        cx.notify();
    }

    fn confirm(&mut self, _: bool, window: &mut Window, cx: &mut Context<ListState<Self>>) {
        let suggestion = self.selected.and_then(|index| self.found.get(index.row)).cloned();
        if let Some(suggestion) = suggestion {
            self.accept(&suggestion, window, cx);
        }
    }
}

fn hint_line(cx: &App) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_2()
        .py_1()
        .text_size(tokens::text_badge())
        .text_color(cx.theme().muted_foreground)
}

fn detail_look(detail: &str, cx: &App) -> (gpui_kit::assets::IconName, gpui_kit::Hsla) {
    use gpui_kit::assets::IconName;
    let theme = cx.theme();
    if matches!(detail, "operator" | "keyword" | "direction" | "value") {
        return (IconName::ChevronRight, theme.muted_foreground);
    }
    let column = FilterColumn {
        name: String::new(),
        data_type: detail.to_owned(),
        enum_labels: Vec::new(),
    };
    match column.kind() {
        ColumnKind::Boolean => (IconName::ToggleLeft, theme.success),
        ColumnKind::Temporal => (IconName::Clock, theme.cyan),
        ColumnKind::Number => (IconName::Hash, theme.muted_foreground),
        ColumnKind::Json => (IconName::Braces, theme.magenta),
        _ => (IconName::Columns3, theme.link),
    }
}
