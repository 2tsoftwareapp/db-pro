use db_pro_protocol::{UiCell, UiQueryResult, UiTableDataSort};
use gpui_kit::component::label::Label;
use gpui_kit::component::table::{Column, ColumnSort, TableDelegate, TableState};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{div, px, App, Context, IntoElement, ParentElement as _, Styled as _, WeakEntity, Window};

use super::QueryWorkbench;

pub(super) struct TableDataRows {
    result: UiQueryResult,
    sort: Option<UiTableDataSort>,
    workbench: WeakEntity<QueryWorkbench>,
}

impl TableDataRows {
    pub(super) fn new(
        result: UiQueryResult,
        sort: Option<UiTableDataSort>,
        workbench: WeakEntity<QueryWorkbench>,
    ) -> Self {
        Self {
            result,
            sort,
            workbench,
        }
    }
}

impl TableDelegate for TableDataRows {
    fn columns_count(&self, _: &App) -> usize {
        self.result.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.result.rows.len()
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
        let mut column = Column::new(
            format!("column-{index}"),
            format!("{} · {}", column.name, column.data_type),
        )
        .sort(sort);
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
        let text = self
            .result
            .rows
            .get(row_index)
            .and_then(|row| row.get(column_index))
            .map(cell_text)
            .unwrap_or_default();
        div()
            .w_full()
            .h_full()
            .px_2()
            .text_size(px(13.))
            .text_color(cx.theme().foreground)
            .child(Label::new(text).text_color(cx.theme().foreground))
    }

    fn cell_label(&self, row_index: usize, column_index: usize, _: &App) -> Option<gpui_kit::SharedString> {
        self.result
            .rows
            .get(row_index)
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
