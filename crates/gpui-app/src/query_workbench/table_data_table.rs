use crate::app::tokens;
use std::collections::HashSet;

use db_pro_protocol::{UiCell, UiQueryResult, UiTableDataSort, UiTableInfo};
use gpui_kit::component::{
    table::{Column, ColumnSort, TableDelegate, TableState},
    ActiveTheme as _,
};
use gpui_kit::{div, px, App, Context, IntoElement, ParentElement as _, Styled as _, WeakEntity, Window};

use super::results_view::{render_typed_grid_cell, row_matches_filter};
use super::QueryWorkbench;

pub(super) struct TableDataRows {
    result: UiQueryResult,
    sort: Option<UiTableDataSort>,
    workbench: WeakEntity<QueryWorkbench>,
    pk_columns: HashSet<String>,
    fk_columns: HashSet<String>,
    staged_cells: HashSet<(usize, usize)>,
    filter: String,
    visible_indices: Option<Vec<usize>>,
}

impl TableDataRows {
    pub(super) fn new(
        result: UiQueryResult,
        sort: Option<UiTableDataSort>,
        workbench: WeakEntity<QueryWorkbench>,
        table_info: Option<&UiTableInfo>,
        staged_cells: HashSet<(usize, usize)>,
    ) -> Self {
        let pk_columns = table_info
            .and_then(|info| info.primary_key.as_ref())
            .map(|cols| cols.iter().cloned().collect())
            .unwrap_or_default();
        let fk_columns = table_info
            .map(|info| {
                info.foreign_keys
                    .iter()
                    .flat_map(|fk| fk.from_columns.iter().cloned())
                    .collect()
            })
            .unwrap_or_default();
        Self {
            result,
            sort,
            workbench,
            pk_columns,
            fk_columns,
            staged_cells,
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
        let indices: Vec<usize> = self
            .result
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row_matches_filter(row, needle))
            .map(|(idx, _)| idx)
            .collect();
        self.visible_indices = Some(indices);
    }

    pub(super) fn actual_row_index(&self, display_row: usize) -> Option<usize> {
        if let Some(visible) = &self.visible_indices {
            return visible.get(display_row).copied();
        }
        (display_row < self.result.rows.len()).then_some(display_row)
    }

    pub(super) fn total_rows_count(&self) -> usize {
        self.result.rows.len()
    }

    pub(super) fn visible_rows_count(&self) -> usize {
        self.visible_indices.as_ref().map_or(self.result.rows.len(), Vec::len)
    }

    pub(super) fn result(&self) -> &UiQueryResult {
        &self.result
    }
}

impl TableDelegate for TableDataRows {
    fn columns_count(&self, _: &App) -> usize {
        self.result.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.visible_rows_count()
    }

    fn column(&self, index: usize, _: &App) -> Column {
        let Some(column) = self.result.columns.get(index) else {
            return Column::new(format!("column-{index}"), "Column");
        };
        let sort = self
            .sort
            .as_ref()
            .filter(|sort| sort.column == column.name)
            .map(|sort| {
                if sort.descending {
                    ColumnSort::Descending
                } else {
                    ColumnSort::Ascending
                }
            })
            .unwrap_or(ColumnSort::Default);
        let is_pk = self.pk_columns.contains(&column.name);
        let is_fk = self.fk_columns.contains(&column.name);
        let label = match (is_pk, is_fk) {
            (true, true) => format!("{} · PK/FK · {}", column.name, column.data_type),
            (true, false) => format!("{} · PK · {}", column.name, column.data_type),
            (false, true) => format!("{} · FK · {}", column.name, column.data_type),
            (false, false) => format!("{} · {}", column.name, column.data_type),
        };
        let mut column = Column::new(format!("column-{index}"), label).sort(sort);
        column.width = px(180.);
        column
    }

    fn perform_sort(
        &mut self,
        column_index: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let Some(column) = self.result.columns.get(column_index).map(|column| column.name.clone()) else {
            return;
        };
        let sort = match sort {
            ColumnSort::Ascending => Some(UiTableDataSort {
                column,
                descending: false,
            }),
            ColumnSort::Descending => Some(UiTableDataSort {
                column,
                descending: true,
            }),
            ColumnSort::Default => None,
        };
        if let Some(workbench) = self.workbench.upgrade() {
            workbench.update(cx, |workbench, _| workbench.sort_table_preview(sort));
        }
    }

    fn render_td(
        &mut self,
        row_index: usize,
        column_index: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(actual_row) = self.actual_row_index(row_index) else {
            return gpui_kit::div().into_any_element();
        };
        let Some(cell) = self.result.rows.get(actual_row).and_then(|row| row.get(column_index)) else {
            return gpui_kit::div().into_any_element();
        };
        let is_dirty = self.staged_cells.contains(&(actual_row, column_index));
        let rendered = render_typed_grid_cell(cell, cx);
        if is_dirty {
            div()
                .w_full()
                .h_full()
                .flex()
                .items_center()
                .gap_1()
                .px_1()
                .rounded(tokens::radius_xs())
                .bg(cx.theme().warning.alpha(0.16))
                .child(
                    div()
                        .w(px(5.))
                        .h(px(5.))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(cx.theme().warning),
                )
                .child(div().flex_1().min_w(px(0.)).child(rendered))
                .into_any_element()
        } else {
            rendered
        }
    }

    fn cell_label(&self, row_index: usize, column_index: usize, _: &App) -> Option<gpui_kit::SharedString> {
        let actual_row = self.actual_row_index(row_index)?;
        self.result
            .rows
            .get(actual_row)
            .and_then(|row| row.get(column_index))
            .map(cell_text)
            .map(Into::into)
    }
}

fn cell_text(cell: &UiCell) -> String {
    match cell {
        UiCell::Null => "NULL".to_owned(),
        UiCell::Boolean(value) => value.to_string(),
        UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => value.clone(),
    }
}
