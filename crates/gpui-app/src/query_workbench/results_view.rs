//! Result statements, summary bar, quick row filter, cell/record inspector, charts, and grid.

use std::rc::Rc;

use db_pro_protocol::{UiCell, UiQueryExecutionOutput, UiQueryResult, UiStatementOutput};
use gpui_kit::{
    assets::IconName as LucideIcon,
    component::{
        button::{Button, ButtonVariants},
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle},
        input::Input,
        label::Label,
        scroll::ScrollableElement as _,
        tab::{Tab, TabBar},
        table::{Column, ColumnSort, DataTable, TableDelegate, TableEvent, TableState},
        tag::Tag,
        ActiveTheme as _, Disableable as _, Sizable as _,
    },
    div,
    gpui::prelude::FluentBuilder as _,
    px, AnyElement, App, AppContext as _, Context, Focusable as _, IntoElement, ParentElement as _, Styled as _,
    TextAlign, Window,
};

use super::{
    cell_inspector_view::{
        render_record_inspector_drawer, RecordInspectorEvent, RecordInspectorInput, ValueInspectorState,
    },
    export::{copy_cell_to_clipboard, copy_row_to_clipboard},
    result_sort::sorted_order,
    QueryWorkbench,
};
use crate::app::{notifications::FeedbackLevel, tokens};

impl QueryWorkbench {
    pub(super) fn ensure_result_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((request_id, output, result_index)) = self.active_result_data() else {
            return;
        };
        let key = (request_id, result_index);
        if self.active_tab().result_table_key == Some(key) {
            return;
        }
        let has_result = output
            .statements
            .get(result_index)
            .and_then(|statement| statement.result_set.as_ref())
            .is_some();
        if !has_result {
            return;
        }
        let filter_text = self.active_tab().result_filter.read(cx).value().to_string();
        let table = cx.new(|cx| {
            let mut delegate = QueryResultTable::new(output, result_index);
            delegate.set_filter(&filter_text);
            TableState::new(delegate, window, cx)
                .cell_selectable(true)
                .col_resizable(true)
        });
        let tab_id = self.active_tab().id.clone();
        let sub = cx.subscribe_in(&table, window, move |this, _, event: &TableEvent, window, cx| {
            this.handle_result_table_event(&tab_id, event, window, cx);
        });
        let tab = self.active_tab_mut();
        tab.result_table_key = Some(key);
        tab.result_table = Some(table);
        tab.result_table_sub = Some(sub);
        tab.selected_cell = None;
        self.record_inspector_row = None;
    }

    fn handle_result_table_event(
        &mut self,
        tab_id: &str,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab_idx) = self.tab_index(tab_id) else {
            return;
        };
        match event {
            TableEvent::SelectCell(row, col) => {
                self.tabs[tab_idx].selected_cell = Some((*row, *col));
                if self.record_inspector_row.is_some() {
                    self.record_inspector_row = Some(*row);
                }
                cx.notify();
            }
            TableEvent::DoubleClickedCell(row, col) => {
                self.tabs[tab_idx].selected_cell = Some((*row, *col));
                self.open_result_cell_inspector(*row, *col, window, cx);
            }
            _ => {}
        }
    }

    pub(super) fn sync_result_filter(&mut self, tab_id: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) else {
            return;
        };
        let filter_text = tab.result_filter.read(cx).value().to_string();
        if let Some(table) = tab.result_table.clone() {
            table.update(cx, |table, cx| {
                table.delegate_mut().set_filter(&filter_text);
                table.refresh(cx);
            });
            tab.selected_cell = None;
        }
        if self.active_tab().id == tab_id {
            self.record_inspector_row = None;
        }
    }

    pub(super) fn open_result_cell_inspector(
        &mut self,
        display_row: usize,
        col_ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((col, cell)) = self.selected_result_cell_data(display_row, col_ix, cx) else {
            return;
        };
        let actual_row = self.actual_result_row_index(display_row, cx);
        let truncated = cell.is_truncated();
        let mut state = ValueInspectorState::open(actual_row, col_ix, &col, cell, truncated);
        state.ensure_editor(window, cx);
        self.value_inspector = Some(state);
        cx.notify();
    }

    fn selected_result_cell_data(
        &self,
        display_row: usize,
        col_ix: usize,
        cx: &App,
    ) -> Option<(db_pro_protocol::UiColumn, UiCell)> {
        let table = self.active_tab().result_table.as_ref()?;
        let delegate = table.read(cx).delegate();
        let result = delegate.result()?;
        let col = result.columns.get(col_ix)?.clone();
        let cell = delegate.row(display_row)?.get(col_ix)?.clone();
        Some((col, cell))
    }

    fn actual_result_row_index(&self, display_row: usize, cx: &App) -> usize {
        self.active_tab()
            .result_table
            .as_ref()
            .and_then(|table| table.read(cx).delegate().source_row_index(display_row))
            .unwrap_or(display_row)
    }

    pub(super) fn copy_selected_result_cell(&mut self, cx: &mut Context<Self>) {
        let Some((row, col)) = self.active_tab().selected_cell else {
            return;
        };
        let Some((_, cell)) = self.selected_result_cell_data(row, col, cx) else {
            return;
        };
        copy_cell_to_clipboard(&cell, cx);
        self.push_toast(FeedbackLevel::Info, "Copied", "Copied cell value to clipboard.");
        cx.notify();
    }

    pub(super) fn copy_selected_result_row(&mut self, cx: &mut Context<Self>) {
        let Some((display_row, _)) = self.active_tab().selected_cell else {
            return;
        };
        let Some(table) = self.active_tab().result_table.clone() else {
            return;
        };
        let (col_count, row_cells) = {
            let delegate = table.read(cx).delegate();
            let Some(result) = delegate.result() else {
                return;
            };
            let Some(row) = delegate.row(display_row) else {
                return;
            };
            (result.columns.len(), row.clone())
        };
        copy_row_to_clipboard(col_count, &row_cells, cx);
        self.push_toast(FeedbackLevel::Info, "Copied", "Copied row as TSV to clipboard.");
        cx.notify();
    }

    pub(super) fn focus_active_results(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(preview) = &self.table_preview {
            if let Some(table) = &preview.table_state {
                let focus = table.read(cx).focus_handle(cx).clone();
                focus.focus(window, cx);
                return;
            }
        }
        if let Some(table) = &self.active_tab().result_table {
            let focus = table.read(cx).focus_handle(cx).clone();
            focus.focus(window, cx);
        }
    }

    pub(super) fn render_results(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(plan) = self.render_plan(cx) {
            return plan;
        }
        let selected = usize::from(matches!(self.active_tab().output_tab, super::OutputTab::Messages));
        let tabs = TabBar::new("query-output-tabs")
            .selected_index(selected)
            .children([Tab::new().label("Results"), Tab::new().label("Messages")])
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                this.active_tab_mut().output_tab = if *index == 1 {
                    super::OutputTab::Messages
                } else {
                    super::OutputTab::Results
                };
                cx.notify();
            }));
        let content = if matches!(self.active_tab().output_tab, super::OutputTab::Messages) {
            self.render_messages(cx)
        } else if let Some((_, output, _)) = self.active_result_data() {
            let tab_output = self.active_tab().output.clone().unwrap_or(output.clone());
            let statement_tabs = self.render_statement_tabs(&tab_output, cx);
            let details = self.render_selected_statement(&output, window, cx);
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .gap_2()
                .child(statement_tabs)
                .child(details)
                .into_any_element()
        } else {
            render_empty_results()
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_2()
            .child(tabs)
            .child(content)
            .into_any_element()
    }

    fn render_messages(&self, cx: &App) -> AnyElement {
        let messages = &self.active_tab().messages;
        if messages.is_empty() {
            return Empty::new()
                .flex_1()
                .header(
                    EmptyHeader::new()
                        .title(EmptyTitle::new().child(Label::new("No query messages yet")))
                        .description(
                            EmptyDescription::new().child(Label::new("Execution summaries and errors appear here.")),
                        ),
                )
                .into_any_element();
        }
        messages
            .iter()
            .rev()
            .fold(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .gap_1(),
                |list, message| {
                    let seconds = message.timestamp_ms / 1000;
                    let time = format!(
                        "{:02}:{:02}:{:02}",
                        (seconds / 3600) % 24,
                        (seconds / 60) % 60,
                        seconds % 60
                    );
                    let mut row = div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().secondary)
                        .child(Label::new(time).text_color(cx.theme().muted_foreground))
                        .child(Label::new(message.statement.clone()))
                        .child(
                            Label::new(format!("{} ms", message.duration_ms)).text_color(cx.theme().muted_foreground),
                        );
                    if let Some(summary) = &message.row_summary {
                        row = row.child(Label::new(summary.clone()).text_color(cx.theme().muted_foreground));
                    }
                    for notice in &message.server_messages {
                        row = row.child(Label::new(notice.clone()).text_color(cx.theme().muted_foreground));
                    }
                    if let Some(error) = &message.error {
                        row = row.child(Label::new(error.clone()).text_color(cx.theme().danger));
                    }
                    list.child(row)
                },
            )
            .into_any_element()
    }

    fn render_statement_tabs(&self, output: &UiQueryExecutionOutput, cx: &mut Context<Self>) -> AnyElement {
        let visible: Vec<usize> = if self.active_tab().output.is_some() {
            output
                .statements
                .iter()
                .enumerate()
                .filter_map(|(idx, stmt)| statement_has_output(stmt).then_some(idx))
                .collect()
        } else {
            Vec::new()
        };
        if visible.len() <= 1 && self.active_tab().pinned_results.is_empty() {
            return div().into_any_element();
        }
        let mut tabs = div().flex().items_center().gap_1p5().w_full();
        for statement_index in visible {
            let selected = self.active_tab().selected_pinned_result.is_none()
                && self.active_tab().selected_statement == statement_index;
            let sql = self
                .active_tab()
                .statement_sql
                .get(statement_index)
                .cloned()
                .unwrap_or_default();
            let label = output.statements.get(statement_index).map_or_else(
                || super::result_state::statement_summary(&sql),
                |statement| super::result_state::result_tab_label(&sql, statement),
            );
            let btn = Button::new(format!("statement-{statement_index}"))
                .small()
                .label(label)
                .tooltip(sql)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_statement(statement_index);
                    cx.notify();
                }));
            tabs = tabs.child(if selected { btn.primary() } else { btn.secondary() });
        }
        for pin in &self.active_tab().pinned_results {
            let request_id = pin.request_id;
            let statement_index = pin.statement_index;
            let selected = self.active_tab().selected_pinned_result == Some((request_id, statement_index));
            let button = Button::new(format!("pinned-result-{}-{statement_index}", request_id.0))
                .small()
                .icon(LucideIcon::Pin)
                .label(pin.label.clone())
                .tooltip(pin.sql.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_pinned_result(request_id, statement_index);
                    cx.notify();
                }));
            tabs = tabs.child(if selected { button.primary() } else { button.secondary() });
        }
        tabs.into_any_element()
    }

    fn render_selected_statement(
        &mut self,
        output: &UiQueryExecutionOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let statement_index = self
            .active_result_data()
            .map_or(self.active_tab().selected_statement, |(_, _, index)| index);
        let Some(statement) = output.statements.get(statement_index) else {
            return div().into_any_element();
        };
        let has_result = statement.result_set.is_some();
        if has_result && !self.chart.visible {
            self.ensure_result_table(window, cx);
        }
        let header = self.render_result_toolbar(statement, cx);
        let body = self.render_statement_body(statement, window, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_2()
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn render_result_toolbar(&self, statement: &UiStatementOutput, cx: &mut Context<Self>) -> AnyElement {
        let summary_text = self.filtered_statement_summary(statement, cx);
        let left = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new(summary_text).text_color(cx.theme().muted_foreground)),
            )
            .when(statement.result_set.is_some() && !self.chart.visible, |row| {
                row.child(
                    div()
                        .w(px(190.))
                        .child(Input::new(&self.active_tab().result_filter).small()),
                )
            });

        let mut right = div().flex().items_center().gap_1p5();
        let can_fetch = statement.result_set.is_some()
            && self.active_tab().selected_pinned_result.is_none()
            && self.active_tab().query_result_truncated
            && self.active_tab().fetchable_query.is_some()
            && self.active_tab().running_request.is_none();
        if can_fetch {
            right = right
                .child(
                    Button::new("fetch-next-query-page")
                        .secondary()
                        .small()
                        .label("Fetch next page")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.fetch_next_page();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("fetch-all-query-rows")
                        .secondary()
                        .small()
                        .label("Fetch all")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.request_fetch_all();
                            cx.notify();
                        })),
                );
        }
        if let Some((request_id, statement_index)) = self.active_tab().selected_pinned_result {
            right = right.child(
                Button::new("unpin-query-result")
                    .ghost()
                    .small()
                    .icon(LucideIcon::PinOff)
                    .label("Unpin")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.unpin_result(request_id, statement_index);
                        cx.notify();
                    })),
            );
        } else {
            let request_id = self.active_tab().output_request;
            let statement_index = self.active_tab().selected_statement;
            let already_pinned = request_id.is_some_and(|request_id| {
                self.active_tab()
                    .pinned_results
                    .iter()
                    .any(|pin| pin.request_id == request_id && pin.statement_index == statement_index)
            });
            right = right.child(
                Button::new("pin-query-result")
                    .ghost()
                    .small()
                    .icon(LucideIcon::Pin)
                    .label(if already_pinned { "Pinned" } else { "Pin" })
                    .disabled(
                        already_pinned
                            || request_id.is_none()
                            || self.active_tab().pinned_results.len() >= super::result_state::MAX_PINNED_RESULTS,
                    )
                    .tooltip(
                        if self.active_tab().pinned_results.len() >= super::result_state::MAX_PINNED_RESULTS {
                            "Maximum of five pinned results per query tab"
                        } else {
                            "Keep this result when the next query runs"
                        },
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.pin_current_result().is_err() {
                            this.push_toast(
                                FeedbackLevel::Warning,
                                "Pin limit reached",
                                "Unpin or close a saved result before pinning another.",
                            );
                        }
                        cx.notify();
                    })),
            );
        }
        if statement.result_set.is_some() {
            if !self.chart.visible {
                right = self.append_selection_actions(right, cx);
                let record_active = self.record_inspector_row.is_some();
                let default_row = self.active_tab().selected_cell.map_or(0, |(row, _)| row);
                right = right.child(
                    Button::new("result-toggle-record")
                        .ghost()
                        .small()
                        .icon(LucideIcon::PanelRight)
                        .label("Record")
                        .tooltip("Toggle Record View")
                        .when(record_active, |btn| btn.text_color(cx.theme().primary))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.record_inspector_row = if this.record_inspector_row.is_some() {
                                None
                            } else {
                                Some(default_row)
                            };
                            cx.notify();
                        })),
                );
            }
            let chart_label = if self.chart.visible { "Table" } else { "Chart" };
            let chart_icon = if self.chart.visible {
                LucideIcon::Table
            } else {
                LucideIcon::ChartPie
            };
            right = right
                .child(
                    Button::new("toggle-chart")
                        .ghost()
                        .small()
                        .icon(chart_icon)
                        .label(chart_label)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.chart.visible = !this.chart.visible;
                            cx.notify();
                        })),
                )
                .child(self.render_export_action(cx));
        }

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(left)
            .child(right)
            .into_any_element()
    }

    fn active_result_data(&self) -> Option<(db_pro_protocol::RequestId, Rc<UiQueryExecutionOutput>, usize)> {
        let tab = self.active_tab();
        if let Some(key) = tab.selected_pinned_result {
            return tab
                .pinned_results
                .iter()
                .find(|pin| (pin.request_id, pin.statement_index) == key)
                .map(|pin| (pin.request_id, pin.output.clone(), pin.statement_index));
        }
        Some((tab.output_request?, tab.output.clone()?, tab.selected_statement))
    }

    fn append_selection_actions(&self, mut row: gpui_kit::Div, cx: &mut Context<Self>) -> gpui_kit::Div {
        let Some((sel_row, sel_col)) = self.active_tab().selected_cell else {
            return row;
        };
        row = row
            .child(
                Button::new("result-copy-cell")
                    .ghost()
                    .icon(LucideIcon::Copy)
                    .label("Cell")
                    .tooltip("Copy selected cell")
                    .on_click(cx.listener(|this, _, _, cx| this.copy_selected_result_cell(cx))),
            )
            .child(
                Button::new("result-copy-row")
                    .ghost()
                    .label("Row")
                    .tooltip("Copy selected row (TSV)")
                    .on_click(cx.listener(|this, _, _, cx| this.copy_selected_result_row(cx))),
            )
            .child(
                Button::new("result-inspect-cell")
                    .ghost()
                    .icon(LucideIcon::Maximize2)
                    .label("Inspect")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_result_cell_inspector(sel_row, sel_col, window, cx);
                    })),
            );
        row
    }

    fn filtered_statement_summary(&self, statement: &UiStatementOutput, cx: &App) -> String {
        let is_current_truncated_result =
            self.active_tab().selected_pinned_result.is_none() && self.active_tab().query_result_truncated;
        let base = statement.result_set.as_ref().map_or_else(
            || statement_summary(statement),
            |result| super::fetch::result_summary(result, is_current_truncated_result),
        );
        let Some(table) = &self.active_tab().result_table else {
            return base;
        };
        let delegate = table.read(cx).delegate();
        if let (Some(total), Some(visible)) = (delegate.total_rows_count(), delegate.filtered_rows_count()) {
            if visible != total {
                return format!("{visible} / {total} filtered · {base}");
            }
        }
        base
    }

    pub(super) fn render_fetch_all_confirmation(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.active_tab().pending_fetch_all {
            return div().into_any_element();
        }
        let row_count = self
            .active_tab()
            .output
            .as_ref()
            .and_then(|output| output.statements.get(self.active_tab().selected_statement))
            .and_then(|statement| statement.result_set.as_ref())
            .map_or(0, |result| result.rows.len());
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().group_box)
            .child(Label::new(format!(
                "Fetch all rows by re-running this read query without a row limit? Current rows: {row_count}."
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("confirm-fetch-all-query-rows")
                            .primary()
                            .small()
                            .label("Fetch all rows")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_fetch_all();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("cancel-fetch-all-query-rows")
                            .secondary()
                            .small()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_fetch_all();
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_statement_body(
        &mut self,
        statement: &UiStatementOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(error) = &statement.error {
            return div()
                .text_color(cx.theme().danger)
                .child(Label::new(error.message.clone()).text_color(cx.theme().danger))
                .into_any_element();
        }
        if let Some(result) = &statement.result_set {
            if self.chart.visible {
                return self.render_result_chart_panel(result, window, cx);
            }
            if let Some(table) = &self.active_tab().result_table {
                let grid = div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .child(DataTable::new(table).stripe(true).bordered(true));
                let drawer = self.render_result_record_drawer(table, cx);
                return div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .child(grid)
                    .children(drawer)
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

    fn render_result_record_drawer(
        &self,
        table: &gpui_kit::Entity<TableState<QueryResultTable>>,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let display_row = self.record_inspector_row?;
        let delegate = table.read(cx).delegate();
        let result = delegate.result()?;
        let row = delegate.row(display_row)?;
        let actual_row = delegate.source_row_index(display_row).unwrap_or(display_row);
        let entity = cx.weak_entity();
        let drawer = render_record_inspector_drawer(
            RecordInspectorInput {
                row_index: actual_row,
                columns: &result.columns,
                row,
            },
            move |event, window, cx| {
                let _ = entity.update(cx, |this, cx| match event {
                    RecordInspectorEvent::Close => {
                        this.record_inspector_row = None;
                        cx.notify();
                    }
                    RecordInspectorEvent::Inspect(col_ix) => {
                        this.open_result_cell_inspector(display_row, col_ix, window, cx);
                    }
                    RecordInspectorEvent::CopyField(_) => {
                        this.push_toast(FeedbackLevel::Info, "Copied", "Copied column name.");
                        cx.notify();
                    }
                    RecordInspectorEvent::CopyValue(_) => {
                        this.push_toast(FeedbackLevel::Info, "Copied", "Copied cell value.");
                        cx.notify();
                    }
                });
            },
            cx,
        );
        Some(drawer)
    }
}

fn render_empty_results() -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .gap_2()
        .child(
            Empty::new().flex_1().min_h(px(0.)).header(
                EmptyHeader::new()
                    .title(EmptyTitle::new().child(Label::new("Run a query to view results")))
                    .description(EmptyDescription::new().child(Label::new("Rows and execution details appear here."))),
            ),
        )
        .into_any_element()
}

pub(super) struct QueryResultTable {
    output: Rc<UiQueryExecutionOutput>,
    result_index: usize,
    order: Option<Vec<usize>>,
    sort: Option<(usize, bool)>,
    filter: String,
    visible_indices: Option<Vec<usize>>,
}

impl QueryResultTable {
    pub(super) fn new(output: Rc<UiQueryExecutionOutput>, result_index: usize) -> Self {
        Self {
            output,
            result_index,
            order: None,
            sort: None,
            filter: String::new(),
            visible_indices: None,
        }
    }

    #[cfg(test)]
    pub(super) fn set_sort(&mut self, sort: Option<(usize, bool)>) {
        self.sort = sort;
        self.order = match (self.sort, self.result()) {
            (Some((column, descending)), Some(result)) => Some(sorted_order(&result.rows, column, descending)),
            _ => None,
        };
        self.rebuild_visible_indices();
    }

    pub(super) fn visible_rows_snapshot(&self) -> Option<(Vec<db_pro_protocol::UiColumn>, Vec<Vec<UiCell>>)> {
        let result = self.result()?;
        let count = self.filtered_rows_count().unwrap_or(0);
        let mut rows = Vec::with_capacity(count);
        for i in 0..count {
            if let Some(row) = self.row(i) {
                rows.push(row.clone());
            }
        }
        Some((result.columns.clone(), rows))
    }

    pub(super) fn set_filter(&mut self, query: &str) {
        self.filter = query.trim().to_ascii_lowercase();
        self.rebuild_visible_indices();
    }

    fn rebuild_visible_indices(&mut self) {
        let Some(result) = self.result() else {
            self.visible_indices = None;
            return;
        };
        if self.filter.is_empty() {
            self.visible_indices = None;
            return;
        }
        let total = result.rows.len();
        let needle = &self.filter;
        let filtered: Vec<usize> = (0..total)
            .filter_map(|pos| {
                let idx = self.order.as_ref().map_or(pos, |order| order[pos]);
                let row = result.rows.get(idx)?;
                row_matches_filter(row, needle).then_some(idx)
            })
            .collect();
        self.visible_indices = Some(filtered);
    }

    pub(super) fn source_row_index(&self, display_row: usize) -> Option<usize> {
        if let Some(visible) = &self.visible_indices {
            return visible.get(display_row).copied();
        }
        self.order
            .as_ref()
            .map_or(Some(display_row), |order| order.get(display_row).copied())
    }

    pub(super) fn row(&self, display_row: usize) -> Option<&Vec<UiCell>> {
        let index = self.source_row_index(display_row)?;
        self.result()?.rows.get(index)
    }

    pub(super) fn result(&self) -> Option<&UiQueryResult> {
        self.output
            .statements
            .get(self.result_index)
            .and_then(|statement| statement.result_set.as_ref())
    }

    fn total_rows_count(&self) -> Option<usize> {
        self.result().map(|r| r.rows.len())
    }

    fn filtered_rows_count(&self) -> Option<usize> {
        self.visible_indices
            .as_ref()
            .map(Vec::len)
            .or_else(|| self.total_rows_count())
    }
}

impl TableDelegate for QueryResultTable {
    fn columns_count(&self, _: &App) -> usize {
        self.result().map_or(0, |result| result.columns.len())
    }

    fn rows_count(&self, _: &App) -> usize {
        if let Some(visible) = &self.visible_indices {
            return visible.len();
        }
        self.result().map_or(0, |result| result.rows.len())
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let Some(column) = self.result().and_then(|result| result.columns.get(col_ix)) else {
            return Column::new(format!("column-{col_ix}"), "Column");
        };
        let numeric = is_numeric_column(&column.data_type);
        let mut column = Column::new(
            format!("column-{col_ix}"),
            format!("{} · {}", column.name, column.data_type),
        );
        column.width = px(180.);
        if numeric {
            column.align = TextAlign::Right;
        }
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
        self.rebuild_visible_indices();
        cx.notify();
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(cell) = self.row(row_ix).and_then(|row| row.get(col_ix)) else {
            return div().into_any_element();
        };
        render_typed_grid_cell(cell, cx)
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &gpui_kit::App) -> Option<gpui_kit::SharedString> {
        self.row(row_ix)
            .and_then(|row| row.get(col_ix))
            .map(cell_text)
            .map(Into::into)
    }
}

pub(super) fn is_numeric_column(data_type: &str) -> bool {
    let name = data_type.trim().split(['(', ' ']).next().unwrap_or_default();
    matches!(
        name.to_ascii_uppercase().as_str(),
        "INT"
            | "INT2"
            | "INT4"
            | "INT8"
            | "INTEGER"
            | "BIGINT"
            | "SMALLINT"
            | "TINYINT"
            | "MEDIUMINT"
            | "SERIAL"
            | "BIGSERIAL"
            | "SMALLSERIAL"
            | "REAL"
            | "FLOAT"
            | "FLOAT4"
            | "FLOAT8"
            | "DOUBLE"
            | "DECIMAL"
            | "NUMERIC"
            | "NUMBER"
            | "MONEY"
    )
}

#[cfg(test)]
#[path = "tests/results_view_tests.rs"]
mod tests;

pub(super) fn render_typed_grid_cell(cell: &UiCell, cx: &App) -> AnyElement {
    let base = div()
        .w_full()
        .h_full()
        .px_2()
        .flex()
        .items_center()
        .text_size(tokens::text_caption());
    match cell {
        UiCell::Null => base
            .child(
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded(tokens::radius_xs())
                    .bg(cx.theme().secondary)
                    .text_size(tokens::text_badge())
                    .italic()
                    .text_color(cx.theme().muted_foreground)
                    .child("NULL"),
            )
            .into_any_element(),
        UiCell::Number(value) => base
            .justify_end()
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().foreground)
            .truncate()
            .child(value.clone())
            .into_any_element(),
        UiCell::Boolean(value) => {
            let tag = if *value {
                Tag::success().outline().xsmall().child("true")
            } else {
                Tag::secondary().outline().xsmall().child("false")
            };
            base.child(tag).into_any_element()
        }
        UiCell::Json(value) | UiCell::Bytes(value) => base
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().foreground)
            .truncate()
            .child(value.clone())
            .into_any_element(),
        UiCell::Text(value) => base
            .text_color(cx.theme().foreground)
            .truncate()
            .child(value.clone())
            .into_any_element(),
    }
}

pub(super) fn row_matches_filter(row: &[UiCell], needle: &str) -> bool {
    row.iter()
        .any(|cell| cell_text(cell).to_ascii_lowercase().contains(needle))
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
