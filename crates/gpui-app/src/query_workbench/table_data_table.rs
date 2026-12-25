//! Rows of an open table as the grid draws them.
//!
//! The grid shows a state column first, then the visible columns. Rows and columns are
//! addressed outside this file by their position in the loaded page, never by where they
//! are on screen.

use std::collections::{HashMap, HashSet};

use db_pro_protocol::{UiCell, UiQueryResult, UiTableDataSort, UiTableInfo};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    menu::ContextMenuExt as _,
    table::{Column, ColumnSort, TableDelegate, TableState},
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, StatefulInteractiveElement as _, Styled as _, TextAlign, WeakEntity, Window,
};

use super::results_view::row_matches_filter;
use super::table_data_cells::{
    column_looks, key_icon, render_default_cell, render_grid_cell, ColumnLook, InlineEditor,
};
use super::table_data_edit::review::RowState;
use super::table_data_grid::GridSelection;
use super::table_data_preview::preview_cell_text;
use super::table_grid_menu::{build_grid_menu, grid_menu_entries};
use super::QueryWorkbench;
use crate::app::tokens;

/// The grid shows the row number and state before the table's own columns.
const STATE_COLUMNS: usize = 1;

pub(super) struct TableDataRows {
    data: TableDataRowsParams,
    looks: Vec<ColumnLook>,
    filter: String,
    visible_indices: Option<Vec<usize>>,
}

pub(super) struct TableDataRowsParams {
    pub(super) result: UiQueryResult,
    /// Data columns on screen, left to right.
    pub(super) columns: Vec<usize>,
    pub(super) sorts: Vec<UiTableDataSort>,
    pub(super) workbench: WeakEntity<QueryWorkbench>,
    pub(super) staged_cells: HashSet<(usize, usize)>,
    pub(super) row_states: Vec<RowState>,
    pub(super) inserted_rows: Vec<Vec<Option<UiCell>>>,
    pub(super) selection: GridSelection,
    pub(super) editor: Option<InlineEditor>,
    pub(super) can_edit: bool,
    /// Whether rows can be ticked now; an open form keeps the rows it was opened for.
    pub(super) can_check: bool,
    /// Number of rows on the pages before this one.
    pub(super) offset: u64,
    /// Widths set by hand, by column name.
    pub(super) widths: HashMap<String, Pixels>,
}

impl TableDataRows {
    pub(super) fn new(data: TableDataRowsParams, info: Option<&UiTableInfo>) -> Self {
        Self {
            looks: column_looks(&data.result, info),
            data,
            filter: String::new(),
            visible_indices: None,
        }
    }

    pub(super) fn set_filter(&mut self, query: &str) {
        self.filter = query.trim().to_ascii_lowercase();
        if self.filter.is_empty() {
            self.visible_indices = None;
            return;
        }
        let needle = &self.filter;
        let rows = self.data.result.rows.iter().enumerate();
        self.visible_indices = Some(
            rows.filter(|(_, row)| row_matches_filter(row, needle))
                .map(|(index, _)| index)
                .collect(),
        );
    }

    pub(super) fn actual_row_index(&self, display_row: usize) -> Option<usize> {
        if let Some(visible) = &self.visible_indices {
            return visible.get(display_row).copied();
        }
        (display_row < self.data.result.rows.len()).then_some(display_row)
    }

    pub(super) fn data_column(&self, display_column: usize) -> Option<usize> {
        self.data
            .columns
            .get(display_column.checked_sub(STATE_COLUMNS)?)
            .copied()
    }

    /// Where a loaded cell is on screen, unless it is filtered out or hidden.
    pub(super) fn display_cell(&self, (row, column): (usize, usize)) -> Option<(usize, usize)> {
        let row = match &self.visible_indices {
            Some(visible) => visible.iter().position(|visible| *visible == row)?,
            None => row,
        };
        let column = self.data.columns.iter().position(|shown| *shown == column)?;
        (row < self.visible_rows_count()).then_some((row, column + STATE_COLUMNS))
    }

    /// Loaded rows that match the search, or `None` without one.
    pub(super) fn matching_rows(&self) -> Option<&[usize]> {
        self.visible_indices.as_deref()
    }

    pub(super) fn total_rows_count(&self) -> usize {
        self.data.result.rows.len()
    }

    pub(super) fn visible_rows_count(&self) -> usize {
        self.visible_indices
            .as_ref()
            .map_or(self.data.result.rows.len(), Vec::len)
    }

    pub(super) fn result(&self) -> &UiQueryResult {
        &self.data.result
    }

    pub(super) fn set_selection(&mut self, selection: GridSelection) {
        self.data.selection = selection;
    }

    /// Names the widths of the columns on screen, leaving out the state column.
    pub(super) fn named_widths(&self, widths: &[Pixels]) -> Vec<(String, Pixels)> {
        let columns = self.data.columns.iter().zip(widths.iter().skip(STATE_COLUMNS));
        columns
            .map(|(column, width)| (self.data.result.columns[*column].name.clone(), *width))
            .collect()
    }

    fn is_highlighted(&self, row: usize) -> bool {
        self.data.selection.rows().contains(&row) || self.data.selection.checked().contains(&row)
    }

    fn row_state(&self, row: usize) -> RowState {
        self.data.row_states.get(row).copied().unwrap_or(RowState::Clean)
    }

    /// States are named only when some row has one, so a plain page stays compact.
    fn names_states(&self) -> bool {
        !self.data.inserted_rows.is_empty() || self.data.row_states.iter().any(|state| *state != RowState::Clean)
    }

    fn inserted_row(&self, display_row: usize) -> Option<&Vec<Option<UiCell>>> {
        let index = display_row.checked_sub(self.visible_rows_count())?;
        self.data.inserted_rows.get(index)
    }

    fn column_sort(&self, name: &str) -> ColumnSort {
        match self.data.sorts.iter().find(|sort| sort.column == name) {
            Some(sort) if sort.descending => ColumnSort::Descending,
            Some(_) => ColumnSort::Ascending,
            None => ColumnSort::Default,
        }
    }

    fn render_state(&self, display_row: usize, cx: &App) -> AnyElement {
        let inserted = self.inserted_row(display_row).is_some();
        let row = self.actual_row_index(display_row);
        let state = row.map_or(RowState::Clean, |row| self.row_state(row));
        let number = match row {
            Some(row) => (self.data.offset + row as u64 + 1).to_string(),
            None => "+".to_owned(),
        };
        let tag = if inserted {
            Some(Tag::success().child("New row"))
        } else {
            match state {
                RowState::Clean => None,
                RowState::Modified => Some(Tag::warning().child("Modified")),
                RowState::Deleted => Some(Tag::danger().child("Deleted")),
                RowState::Conflict => Some(Tag::danger().child("Conflict")),
            }
        };
        div()
            .flex()
            .items_center()
            .gap_2()
            .size_full()
            .px_2()
            .text_size(tokens::text_caption())
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().muted_foreground)
            .children(row.map(|row| self.render_row_check(row)))
            .child(number)
            .child(div().flex_1())
            .children(tag.map(|tag| tag.outline().xsmall()))
            .into_any_element()
    }

    /// The tick of one row. The press stays here, so the row is not selected as well.
    fn render_row_check(&self, row: usize) -> AnyElement {
        let workbench = self.data.workbench.clone();
        div()
            .id(("row-check-area", row))
            .flex_shrink_0()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                Checkbox::new(("row-check", row))
                    .small()
                    .accessibility_label("Tick this row for bulk actions")
                    .checked(self.data.selection.checked().contains(&row))
                    .disabled(!self.data.can_check)
                    .on_click(move |_, _, cx| {
                        let _ = workbench.update(cx, |this, cx| this.toggle_row_check(row, cx));
                    }),
            )
            .into_any_element()
    }

    fn render_all_check(&self) -> AnyElement {
        let workbench = self.data.workbench.clone();
        let shown = self.visible_rows_count();
        let shown_rows = (0..shown).filter_map(|row| self.actual_row_index(row));
        let checked = self.data.selection.checked_among(shown_rows);
        Checkbox::new("all-rows-check")
            .small()
            .accessibility_label("Tick every row on this page")
            .checked(checked > 0 && checked == shown)
            .indeterminate(checked > 0 && checked < shown)
            .disabled(!self.data.can_check || shown == 0)
            .on_click(move |_, _, cx| {
                let _ = workbench.update(cx, |this, cx| this.toggle_all_row_checks(cx));
            })
            .into_any_element()
    }

    fn render_value(&self, display_row: usize, row: usize, column: usize, cx: &App) -> Option<AnyElement> {
        let cell = self.data.result.rows.get(row)?.get(column)?;
        let look = self.looks.get(column)?;
        let state = self.row_state(row);
        let staged = self.data.staged_cells.contains(&(row, column));
        let conflicting = staged && state == RowState::Conflict;
        let selected = self.data.selection.contains(row, column);
        let colors = cx.theme().colors;
        let marker = if conflicting { colors.danger } else { colors.warning };
        Some(
            div()
                .flex()
                .items_center()
                .size_full()
                .when(staged, |cell| cell.bg(marker.alpha(0.16)))
                .when(selected, |cell| cell.bg(colors.primary.alpha(0.14)))
                .when(!conflicting, |cell| {
                    cell.border_r_1().border_color(colors.table_row_border)
                })
                .when(conflicting, |cell| cell.border_1().border_color(colors.danger))
                .when(look.is_read_only && !look.is_primary_key, |cell| cell.opacity(0.75))
                .when(state == RowState::Deleted, |cell| cell.line_through().opacity(0.6))
                .when(staged, |cell| {
                    cell.child(div().ml_1().size_1p5().flex_shrink_0().rounded_full().bg(marker))
                })
                .when(look.is_foreign_key && *cell != UiCell::Null, |cell| {
                    cell.child(self.render_link_button(display_row, row, column))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(render_grid_cell(cell, look, cx)),
                )
                .into_any_element(),
        )
    }

    fn render_data_cell(&self, display_row: usize, column: usize, cx: &App) -> AnyElement {
        if let Some(row) = self.inserted_row(display_row) {
            return match (row.get(column), self.looks.get(column)) {
                (Some(Some(cell)), Some(look)) => render_grid_cell(cell, look, cx),
                _ => render_default_cell(cx),
            };
        }
        let Some(row) = self.actual_row_index(display_row) else {
            return div().into_any_element();
        };
        let editor = self.data.editor.as_ref().filter(|editor| editor.cell == (row, column));
        editor
            .and_then(|editor| editor.render(self.looks.get(column), &self.data.workbench, cx))
            .or_else(|| self.render_value(display_row, row, column, cx))
            .unwrap_or_else(|| div().into_any_element())
    }

    /// Adds the right-click menu. The table's own menu never opens from a selectable cell,
    /// because the cell stops the press before the table sees it.
    fn with_menu(
        &self,
        content: AnyElement,
        (display_row, index): (usize, usize),
        (row, column): (usize, Option<usize>),
    ) -> AnyElement {
        let (state, can_edit) = (self.row_state(row), self.data.can_edit);
        let (on_press, workbench) = (self.data.workbench.clone(), self.data.workbench.clone());
        div()
            .id((
                "grid-cell-menu",
                display_row * self.data.result.columns.len().max(index + 1) + index,
            ))
            .size_full()
            .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                let _ = on_press.update(cx, |this, cx| this.select_grid_target(row, column, cx));
            })
            .child(content)
            .context_menu(move |menu, _, _| build_grid_menu(menu, grid_menu_entries(state, can_edit), &workbench))
            .into_any_element()
    }

    fn render_link_button(&self, display_row: usize, row: usize, column: usize) -> AnyElement {
        let workbench = self.data.workbench.clone();
        Button::new((
            "open-foreign-row",
            display_row * self.data.result.columns.len() + column,
        ))
        .ghost()
        .xsmall()
        .icon(LucideIcon::SquareArrowOutUpRight)
        .tooltip("Open the referenced row")
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let _ = workbench.update(cx, |this, cx| this.open_foreign_row(row, column, window, cx));
        })
        .into_any_element()
    }
}

impl TableDelegate for TableDataRows {
    fn columns_count(&self, _: &App) -> usize {
        self.data.columns.len() + STATE_COLUMNS
    }

    fn rows_count(&self, _: &App) -> usize {
        self.visible_rows_count() + self.data.inserted_rows.len()
    }

    fn column(&self, index: usize, _: &App) -> Column {
        if index < STATE_COLUMNS {
            let width = if self.names_states() {
                tokens::grid_row_state_width()
            } else {
                tokens::grid_row_number_width()
            };
            return Column::new("row-state", "#")
                .width(width)
                .min_width(width)
                .p_0()
                .fixed_left()
                .resizable(false)
                .movable(false);
        }
        let Some(data_index) = self.data_column(index) else {
            return Column::new(format!("column-{index}"), "Column");
        };
        let (column, look) = (&self.data.result.columns[data_index], &self.looks[data_index]);
        let header_chars = column.name.chars().count() + look.type_label.chars().count();
        let fitting = if look.is_temporal {
            tokens::query_temporal_column_width()
        } else {
            tokens::grid_column_width(header_chars)
        };
        let mut shown = Column::new(format!("column-{data_index}"), column.name.clone())
            .width(self.data.widths.get(&column.name).copied().unwrap_or(fitting))
            .sort(self.column_sort(&column.name))
            .p_0()
            .movable(false);
        if look.is_numeric {
            shown.align = TextAlign::Right;
        }
        shown
    }

    fn render_th(&mut self, index: usize, _: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .size_full()
            .min_w_0()
            .gap_2()
            .px_2()
            .text_size(tokens::text_caption());
        let Some(data_index) = self.data_column(index) else {
            return header
                .text_color(cx.theme().muted_foreground)
                .child(self.render_all_check())
                .child("#")
                .child(div().flex_1())
                .when(self.names_states(), |header| header.child("State"));
        };
        let (column, look) = (&self.data.result.columns[data_index], &self.looks[data_index]);
        let sorted = self.column_sort(&column.name) != ColumnSort::Default;
        header
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .min_w_0()
                    .children(key_icon(look.is_primary_key, look.is_foreign_key, cx))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if sorted { cx.theme().blue } else { cx.theme().foreground })
                            .child(column.name.clone()),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(type_color(look, cx))
                    .child(look.type_label.clone()),
            )
    }

    fn render_tr(
        &mut self,
        display_row: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let row = div().id(("table-data-row", display_row));
        let colors = cx.theme().colors;
        if self.inserted_row(display_row).is_some() {
            return row.bg(colors.success.alpha(0.10));
        }
        let Some(actual_row) = self.actual_row_index(display_row) else {
            return row;
        };
        match self.row_state(actual_row) {
            RowState::Deleted => row.bg(colors.danger.alpha(0.08)),
            RowState::Conflict => row.bg(colors.danger.alpha(0.14)),
            _ if self.is_highlighted(actual_row) => row.bg(colors.primary.alpha(0.08)),
            _ => row,
        }
    }

    fn perform_sort(
        &mut self,
        index: usize,
        sort: ColumnSort,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let Some(data_index) = self.data_column(index) else {
            return;
        };
        let column = self.data.result.columns[data_index].name.clone();
        let sort = match sort {
            ColumnSort::Ascending => Some(false),
            ColumnSort::Descending => Some(true),
            ColumnSort::Default => None,
        }
        .map(|descending| UiTableDataSort { column, descending });
        let _ = self
            .data
            .workbench
            .update(cx, |workbench, cx| workbench.sort_table_preview(sort, window, cx));
    }

    fn render_td(
        &mut self,
        display_row: usize,
        index: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let column = self.data_column(index);
        let content = match column {
            Some(column) => self.render_data_cell(display_row, column, cx),
            None => self.render_state(display_row, cx),
        };
        match self.actual_row_index(display_row) {
            Some(row) => self.with_menu(content, (display_row, index), (row, column)),
            None => content,
        }
    }

    fn cell_label(&self, display_row: usize, index: usize, _: &App) -> Option<gpui_kit::SharedString> {
        let column = self.data_column(index)?;
        let text = match self.inserted_row(display_row) {
            Some(row) => row
                .get(column)?
                .as_ref()
                .map_or_else(|| "DEFAULT".to_owned(), preview_cell_text),
            None => {
                let row = self.actual_row_index(display_row)?;
                preview_cell_text(self.data.result.rows.get(row)?.get(column)?)
            }
        };
        Some(text.into())
    }
}

fn type_color(look: &ColumnLook, cx: &App) -> gpui_kit::Hsla {
    if !look.enum_labels.is_empty() {
        cx.theme().magenta
    } else if look.is_temporal {
        cx.theme().cyan
    } else if look.type_label.starts_with("bool") {
        cx.theme().success
    } else {
        cx.theme().muted_foreground
    }
}
