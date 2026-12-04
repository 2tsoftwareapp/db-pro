//! Result statements, their summary and the result grid.

use std::rc::Rc;

use super::result_sort::sorted_order;
use super::QueryWorkbench;
use db_pro_protocol::{UiCell, UiQueryExecutionOutput, UiQueryResult, UiStatementOutput};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle},
    label::Label,
    table::{Column, ColumnSort, DataTable, TableDelegate, TableState},
    ActiveTheme as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, App, AppContext as _, Context, IntoElement, ParentElement as _, Styled as _, Window};

impl QueryWorkbench {
    pub(super) fn ensure_result_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = self.active_tab();
        let Some(request_id) = tab.output_request else {
            return;
        };
        let key = (request_id, tab.selected_statement);
        if tab.result_table_key == Some(key) {
            return;
        }
        let Some(output) = tab.output.clone() else {
            return;
        };
        let has_result = output
            .statements
            .get(tab.selected_statement)
            .and_then(|statement| statement.result_set.as_ref())
            .is_some();
        if !has_result {
            return;
        }
        let result_index = tab.selected_statement;
        let table = cx.new(|cx| TableState::new(QueryResultTable::new(output, result_index), window, cx));
        let tab = self.active_tab_mut();
        tab.result_table_key = Some(key);
        tab.result_table = Some(table);
    }

    pub(super) fn render_results(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(plan) = self.render_plan(cx) {
            return plan;
        }
        let Some(output) = self.active_tab().output.clone() else {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .gap_2()
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(cx.theme().muted_foreground)
                        .child(Label::new("Results").text_color(cx.theme().muted_foreground)),
                )
                .child(
                    Empty::new().flex_1().min_h(px(0.)).header(
                        EmptyHeader::new()
                            .title(EmptyTitle::new().child(Label::new("Run a query to view results")))
                            .description(
                                EmptyDescription::new().child(Label::new("Rows and execution details appear here.")),
                            ),
                    ),
                )
                .into_any_element();
        };
        let tabs = self.render_statement_tabs(&output, cx);
        let details = self.render_selected_statement(&output, window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_2()
            .child(tabs)
            .child(details)
            .into_any_element()
    }

    fn render_statement_tabs(&self, output: &UiQueryExecutionOutput, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tabs = div().flex().items_center().gap_2().w_full();
        for (statement_index, statement) in output.statements.iter().enumerate() {
            if !statement_has_output(statement) {
                continue;
            }
            let selected = self.active_tab().selected_statement == statement_index;
            tabs = tabs.child(
                Button::new(format!("statement-{statement_index}"))
                    .when(selected, |button| button.primary())
                    .when(!selected, |button| button.secondary())
                    .label(format!("Statement {}", statement_index + 1))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_statement(statement_index);
                        cx.notify();
                    })),
            );
        }
        tabs
    }

    fn render_selected_statement(
        &mut self,
        output: &UiQueryExecutionOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(statement) = output.statements.get(self.active_tab().selected_statement) else {
            return div().into_any_element();
        };
        let summary = div()
            .text_size(px(13.))
            .text_color(cx.theme().muted_foreground)
            .child(Label::new(statement_summary(statement)).text_color(cx.theme().muted_foreground));
        let body = self.render_statement_body(statement, window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_2()
            .child(div().flex().items_center().justify_between().child(summary).when(
                statement.result_set.is_some(),
                |row| {
                    let label = if self.chart.visible { "Show table" } else { "Show chart" };
                    row.child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                Button::new("toggle-chart")
                                    .secondary()
                                    .label(label)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.chart.visible = !this.chart.visible;
                                        cx.notify();
                                    })),
                            )
                            .child(self.render_export_action(cx)),
                    )
                },
            ))
            .child(body)
            .into_any_element()
    }

    fn render_statement_body(
        &mut self,
        statement: &UiStatementOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if let Some(error) = &statement.error {
            return div()
                .text_color(cx.theme().danger)
                .child(Label::new(error.message.clone()).text_color(cx.theme().danger))
                .into_any_element();
        }
        if let Some(result) = &statement.result_set {
            if self.chart.visible {
                return self.render_result_chart(result, cx);
            }
            self.ensure_result_table(window, cx);
            if let Some(table) = &self.active_tab().result_table {
                return div()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .child(DataTable::new(table).stripe(false).bordered(true))
                    .into_any_element();
            }
        }
        div()
            .flex_1()
            .min_h(px(0.))
            .text_color(cx.theme().muted_foreground)
            .child(Label::new("This statement did not return rows.").text_color(cx.theme().muted_foreground))
            .into_any_element()
    }
}

pub(super) struct QueryResultTable {
    output: Rc<UiQueryExecutionOutput>,
    result_index: usize,
    /// Display order as indices into the fetched rows; `None` is fetch order.
    order: Option<Vec<usize>>,
    sort: Option<(usize, bool)>,
}

impl QueryResultTable {
    fn new(output: Rc<UiQueryExecutionOutput>, result_index: usize) -> Self {
        Self {
            output,
            result_index,
            order: None,
            sort: None,
        }
    }

    fn row(&self, display_row: usize) -> Option<&Vec<UiCell>> {
        let index = self
            .order
            .as_ref()
            .map_or(Some(display_row), |order| order.get(display_row).copied())?;
        self.result()?.rows.get(index)
    }

    fn result(&self) -> Option<&UiQueryResult> {
        self.output
            .statements
            .get(self.result_index)
            .and_then(|statement| statement.result_set.as_ref())
    }
}

impl TableDelegate for QueryResultTable {
    fn columns_count(&self, _: &App) -> usize {
        self.result().map_or(0, |result| result.columns.len())
    }

    fn rows_count(&self, _: &App) -> usize {
        self.result().map_or(0, |result| result.rows.len())
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let Some(column) = self.result().and_then(|result| result.columns.get(col_ix)) else {
            return Column::new(format!("column-{col_ix}"), "Column");
        };
        let mut column = Column::new(
            format!("column-{col_ix}"),
            format!("{} · {}", column.name, column.data_type),
        );
        column.width = px(180.);
        column.sort(match self.sort {
            Some((sorted, descending)) if sorted == col_ix => {
                if descending {
                    ColumnSort::Descending
                } else {
                    ColumnSort::Ascending
                }
            }
            _ => ColumnSort::Default,
        })
    }

    fn perform_sort(&mut self, col_ix: usize, sort: ColumnSort, _: &mut Window, cx: &mut Context<TableState<Self>>) {
        self.sort = match sort {
            ColumnSort::Ascending => Some((col_ix, false)),
            ColumnSort::Descending => Some((col_ix, true)),
            ColumnSort::Default => None,
        };
        self.order = match (self.sort, self.result()) {
            (Some((column, descending)), Some(result)) => Some(sorted_order(&result.rows, column, descending)),
            _ => None,
        };
        cx.notify();
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let text = self
            .row(row_ix)
            .and_then(|row| row.get(col_ix))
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

    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &gpui_kit::App) -> Option<gpui_kit::SharedString> {
        self.row(row_ix)
            .and_then(|row| row.get(col_ix))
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

fn statement_has_output(statement: &UiStatementOutput) -> bool {
    statement.result_set.is_some() || statement.affected_rows.is_some() || statement.error.is_some()
}

fn statement_summary(statement: &UiStatementOutput) -> String {
    if let Some(result) = &statement.result_set {
        format!("{} row(s) · {} ms", result.row_count, result.duration_ms)
    } else if let Some(rows) = statement.affected_rows {
        format!("{rows} row(s) affected · {} ms", statement.duration_ms)
    } else if statement.error.is_some() {
        format!("Statement {} failed", statement.statement_index + 1)
    } else {
        statement
            .message
            .clone()
            .unwrap_or_else(|| "Statement completed".to_owned())
    }
}
