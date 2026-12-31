//! Rows of an open table as the grid draws them.
//!
//! The grid shows a row number first, then the visible columns. Rows and columns are
//! addressed outside this file by their position in the loaded page, never by where they
//! are on screen.

use std::collections::{HashMap, HashSet};

use db_pro_design_tokens as scale;
use db_pro_protocol::{UiCell, UiQueryResult, UiTableDataSort, UiTableInfo};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    menu::ContextMenuExt as _,
    table::{Column, ColumnSort, TableDelegate, TableState},
    tooltip::Tooltip,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, App, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, StatefulInteractiveElement as _, Styled as _, TextAlign, WeakEntity, Window,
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
const ROW_NUMBER_COLUMNS: usize = 1;
const SAMPLE_ROWS: usize = 64;
const MAX_VALUE_CHARS: usize = 40;
const CELL_INSET: f32 = 2. * scale::SPACE_SM + scale::SPACE_XS;

fn row_number_width(last_row: u64) -> Pixels {
    let digits = last_row.checked_ilog10().unwrap_or(0) + 1;
    let controls = scale::ICON_DEFAULT + scale::ICON_TOOLBAR + 2. * scale::SPACE_XS;
    px(controls + 2. * scale::SPACE_SM + digits as f32 * scale::GRID_HEADER_CHAR_WIDTH)
        .clamp(tokens::grid_row_number_width(), tokens::grid_row_state_width())
}

/// Inserted rows don't have a loaded row number yet.
fn row_marker(state: Option<RowState>) -> Option<(&'static str, &'static str)> {
    match state {
        Some(RowState::Clean) => None,
        Some(RowState::Modified) => Some(("✎", "Modified")),
        Some(RowState::Deleted) => Some(("−", "Deleted")),
        Some(RowState::Conflict) => Some(("!", "Conflict")),
        None => Some(("+", "New row")),
    }
}

#[derive(Clone, Default)]
pub(super) struct ColumnWidths {
    fitted: HashMap<String, Pixels>,
    manual: HashMap<String, Pixels>,
}

impl ColumnWidths {
    pub(super) fn fit(&mut self, result: &UiQueryResult) {
        self.fitted.clear();
        self.fitted.extend(
            result
                .columns
                .iter()
                .map(|column| column.name.clone())
                .zip(fitted_widths(result)),
        );
    }

    fn get(&self, name: &str) -> Pixels {
        self.manual.get(name).copied().unwrap_or_else(|| self.fitted[name])
    }

    fn resize(&mut self, name: &str, width: Pixels) {
        // Kit sends the entire row of widths even when only one handle moved.
        if self.get(name) != width {
            self.manual.insert(name.to_owned(), width);
        }
    }
}

pub(super) const GRID_ROW_HEIGHT: f32 = scale::FONT_SIZE_CAPTION + 2. * scale::SPACE_SM;
pub(super) const GRID_HEADER_HEIGHT: f32 = 2. * scale::FONT_SIZE_BODY_SM * 1.5;

/// Query results can have duplicate column names, so return widths in projection order.
pub(super) fn fitted_widths(result: &UiQueryResult) -> impl Iterator<Item = Pixels> + '_ {
    let min_width = px(scale::GRID_HEADER_PADDING + scale::ICON_DEFAULT);
    let max_width = px(CELL_INSET + MAX_VALUE_CHARS as f32 * scale::GRID_HEADER_CHAR_WIDTH);
    result.columns.iter().enumerate().map(move |(index, column)| {
        let name = column.name.chars().count();
        // Short labels need less than the shared grid token's 128px minimum.
        let header = tokens::grid_column_width(name).min(px(
            scale::GRID_HEADER_PADDING + name as f32 * scale::GRID_HEADER_CHAR_WIDTH
        ));
        // The second line shares space with the filter and sort controls.
        let controls = 2. * (scale::ICON_LG + scale::SPACE_SM);
        let type_chars = column.data_type.chars().take(14).count();
        let type_width = px(controls + type_chars as f32 * scale::FONT_SIZE_BADGE * 0.6);
        let chars = result
            .rows
            .iter()
            .take(SAMPLE_ROWS)
            .filter_map(|row| row.get(index))
            .map(cell_chars)
            .max()
            .unwrap_or_default();
        let content = px(CELL_INSET + chars as f32 * scale::GRID_HEADER_CHAR_WIDTH);
        header.max(type_width).max(content).clamp(min_width, max_width)
    })
}

fn cell_chars(cell: &UiCell) -> usize {
    match cell {
        UiCell::Null => 4,
        UiCell::Boolean(_) => 5,
        UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => {
            value.chars().take(MAX_VALUE_CHARS).count()
        }
    }
}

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
    pub(super) widths: ColumnWidths,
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
            .get(display_column.checked_sub(ROW_NUMBER_COLUMNS)?)
            .copied()
    }

    /// Where a loaded cell is on screen, unless it is filtered out or hidden.
    pub(super) fn display_cell(&self, (row, column): (usize, usize)) -> Option<(usize, usize)> {
        let row = match &self.visible_indices {
            Some(visible) => visible.iter().position(|visible| *visible == row)?,
            None => row,
        };
        let column = self.data.columns.iter().position(|shown| *shown == column)?;
        (row < self.visible_rows_count()).then_some((row, column + ROW_NUMBER_COLUMNS))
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

    pub(super) fn save_widths(&self, widths: &[Pixels], saved: &mut ColumnWidths) {
        for (column, width) in self.data.columns.iter().zip(widths.iter().skip(ROW_NUMBER_COLUMNS)) {
            saved.resize(&self.data.result.columns[*column].name, *width);
        }
    }

    fn is_highlighted(&self, row: usize) -> bool {
        self.data.selection.rows().contains(&row) || self.data.selection.checked().contains(&row)
    }

    fn row_state(&self, row: usize) -> RowState {
        self.data.row_states.get(row).copied().unwrap_or(RowState::Clean)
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

    fn render_row_number(&self, display_row: usize, cx: &App) -> AnyElement {
        let row = self.actual_row_index(display_row);
        let state = row.map(|row| self.row_state(row));
        let marker = row_marker(state).map(|(symbol, label)| {
            let color = match state {
                None => cx.theme().success,
                Some(RowState::Modified) => cx.theme().warning,
                _ => cx.theme().danger,
            };
            div()
                .id(("row-marker", display_row))
                .aria_label(label)
                .text_color(color)
                .font_weight(FontWeight::BOLD)
                .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
                .child(symbol)
        });
        div()
            .flex()
            .items_center()
            .gap_1()
            .size_full()
            .px_2()
            .text_size(tokens::text_caption())
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().muted_foreground)
            .children(row.map(|row| self.render_row_check(row)))
            .children(row.map(|row| (self.data.offset + row as u64 + 1).to_string()))
            .children(marker)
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
        self.data.columns.len() + ROW_NUMBER_COLUMNS
    }

    fn rows_count(&self, _: &App) -> usize {
        self.visible_rows_count() + self.data.inserted_rows.len()
    }

    fn column(&self, index: usize, _: &App) -> Column {
        if index < ROW_NUMBER_COLUMNS {
            let width = row_number_width(self.data.offset.saturating_add(self.data.result.rows.len() as u64));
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
        let mut shown = Column::new(format!("column-{data_index}"), column.name.clone())
            .width(self.data.widths.get(&column.name))
            .min_width(px(scale::GRID_HEADER_PADDING))
            .sort(self.column_sort(&column.name))
            .p_0()
            .movable(false);
        if look.is_primary_key {
            shown = shown.fixed_left();
        }
        if look.is_numeric {
            shown.align = TextAlign::Right;
        }
        shown
    }

    fn render_th(&mut self, index: usize, _: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        let header = div().flex().size_full().min_w_0().text_size(tokens::text_caption());
        let Some(data_index) = self.data_column(index) else {
            return header
                .items_center()
                .gap_1()
                .px_2()
                .text_color(cx.theme().muted_foreground)
                .child(self.render_all_check())
                .child("#")
                .child(div().flex_1());
        };
        let (column, look) = (&self.data.result.columns[data_index], &self.looks[data_index]);
        let sorted = self.column_sort(&column.name) != ColumnSort::Default;
        let workbench = self.data.workbench.clone();
        let name = column.name.clone();
        let filter = Button::new(("filter-table-column", data_index))
            .ghost()
            .xsmall()
            .icon(LucideIcon::Funnel)
            .accessibility_label(format!("Filter by {name}"))
            .tooltip(format!("Filter by {name} on the server (WHERE)"))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                let _ = workbench.update(cx, |this, cx| {
                    if let Some(preview) = &this.table_preview {
                        preview.filter.focus_column(&name, window, cx);
                    }
                });
            });
        header
            .pl_1p5()
            .flex_col()
            .justify_center()
            .when(look.is_numeric, |header| header.items_end())
            .when(!look.is_numeric, |header| header.items_start())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .max_w_full()
                    .children(key_icon(look.is_primary_key, look.is_foreign_key, cx))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(tokens::text_ui())
                            .text_color(if sorted { cx.theme().blue } else { cx.theme().foreground })
                            .child(column.name.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .max_w_full()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(tokens::text_badge())
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(look.type_label.clone()),
                    )
                    .child(filter),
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
            None => self.render_row_number(display_row, cx),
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

#[cfg(test)]
#[path = "tests/table_data_table_tests.rs"]
mod tests;
