//! The tables that list the objects of a section.

use std::collections::HashMap;

use gpui_kit::component::{
    table::{Column, TableDelegate, TableEvent, TableState},
    tag::Tag,
    ActiveTheme as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, App, AppContext as _, Context, Entity, Hsla, IntoElement, ParentElement as _, SharedString, Styled as _,
    Subscription, Window,
};

use super::model::{ObjectKey, ObjectList, StagedKind};
use super::rows::{columns, Cell, ListRow, Tone};
use super::QueryWorkbench;
use crate::app::{theme::error_accent, tokens};

pub(super) struct ListDelegate {
    list: ObjectList,
    rows: Vec<ListRow>,
}

impl TableDelegate for ListDelegate {
    fn columns_count(&self, _: &App) -> usize {
        columns(self.list).len() + 1
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    /// The first column numbers the rows.
    fn column(&self, col_ix: usize, _: &App) -> Column {
        let Some(at) = col_ix.checked_sub(1) else {
            let mut number = Column::new("number", "#");
            number.width = tokens::properties_number_width();
            return number;
        };
        let (title, width) = columns(self.list)[at];
        let mut column = Column::new(title, title);
        column.width = px(width);
        column
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let colors = cx.theme().colors;
        let base = div()
            .size_full()
            .flex()
            .items_center()
            .text_size(tokens::text_caption())
            .font_family(cx.theme().mono_font_family.clone());
        let Some(row) = self.rows.get(row_ix) else {
            return base;
        };
        let Some(at) = col_ix.checked_sub(1) else {
            return base.text_color(colors.muted_foreground).child((row_ix + 1).to_string());
        };
        let Some(cell) = row.cells.get(at) else {
            return base;
        };
        if cell.tag {
            return base.child(tone_tag(cell));
        }
        let dropped = row.staged == Some(StagedKind::Drop);
        base.child(
            div()
                .min_w_0()
                .truncate()
                .when(at == 0, |name| name.font_semibold())
                .text_color(if dropped {
                    colors.muted_foreground
                } else {
                    tone_color(cell.tone, cx)
                })
                .when(dropped, |text| text.line_through())
                .child(one_line(&cell.text)),
        )
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &App) -> Option<SharedString> {
        let row = self.rows.get(row_ix)?;
        Some(match col_ix.checked_sub(1) {
            None => (row_ix + 1).to_string().into(),
            Some(at) => row.cells.get(at)?.text.clone().into(),
        })
    }
}

/// Expressions can hold line breaks; a row has room for one line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn tone_color(tone: Tone, cx: &App) -> Hsla {
    let theme = cx.theme();
    match tone {
        Tone::Normal => theme.foreground,
        Tone::Muted => theme.muted_foreground,
        Tone::Primary => theme.blue,
        Tone::Info => theme.cyan,
        Tone::Special => theme.magenta,
        Tone::Success => theme.success,
        Tone::Warning => theme.warning,
        Tone::Danger => error_accent(theme),
    }
}

pub(super) fn tone_tag(cell: &Cell) -> Tag {
    let tag = match cell.tone {
        Tone::Normal | Tone::Muted | Tone::Special => Tag::secondary(),
        Tone::Primary | Tone::Info => Tag::info(),
        Tone::Success => Tag::success(),
        Tone::Warning => Tag::warning(),
        Tone::Danger => Tag::danger(),
    };
    tag.outline().xsmall().child(cell.text.clone())
}

struct ListTable {
    state: Entity<TableState<ListDelegate>>,
    _subscription: Subscription,
}

/// The tables made so far. They keep their scroll position while rows change underneath.
pub(super) struct ListTables {
    tables: HashMap<ObjectList, ListTable>,
    stale: bool,
}

impl Default for ListTables {
    fn default() -> Self {
        Self {
            tables: HashMap::new(),
            stale: true,
        }
    }
}

impl ListTables {
    pub(super) fn mark_stale(&mut self) {
        self.stale = true;
    }

    /// True once after rows, filters or the selection changed.
    pub(super) fn take_stale(&mut self) -> bool {
        std::mem::take(&mut self.stale)
    }

    pub(super) fn get(&self, list: ObjectList) -> Option<&Entity<TableState<ListDelegate>>> {
        self.tables.get(&list).map(|table| &table.state)
    }

    pub(super) fn show(
        &mut self,
        list: ObjectList,
        rows: Vec<ListRow>,
        selected: Option<&ObjectKey>,
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) {
        let table = self
            .tables
            .entry(list)
            .or_insert_with(|| create_table(list, window, cx));
        let selected = selected.and_then(|key| rows.iter().position(|row| row.key == *key));
        table.state.update(cx, |table, cx| {
            table.delegate_mut().rows = rows;
            match selected {
                Some(row) if table.selected_row() == Some(row) => {}
                Some(row) => table.set_selected_row(row, cx),
                None => table.clear_selection(cx),
            }
            table.refresh(cx);
        });
    }
}

fn create_table(list: ObjectList, window: &mut Window, cx: &mut Context<QueryWorkbench>) -> ListTable {
    let delegate = ListDelegate { list, rows: Vec::new() };
    let state = cx.new(|cx| TableState::new(delegate, window, cx).col_resizable(true));
    let subscription = cx.subscribe(&state, |workbench, table, event: &TableEvent, cx| {
        let TableEvent::SelectRow(row) = event else {
            return;
        };
        let key = table.read(cx).delegate().rows.get(*row).map(|row| row.key.clone());
        if let Some(key) = key {
            workbench.select_properties_object(key, cx);
        }
    });
    ListTable {
        state,
        _subscription: subscription,
    }
}

pub(super) fn row_count(table: &Entity<TableState<ListDelegate>>, cx: &App) -> usize {
    table.read(cx).delegate().rows.len()
}
