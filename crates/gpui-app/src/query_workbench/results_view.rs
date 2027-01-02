//! Rows of the selected statement: grid, quick filter, cell and record inspector.

use std::rc::Rc;

use db_pro_design_tokens as scale;
use db_pro_protocol::{UiCell, UiExportSource, UiQueryExecutionOutput, UiQueryResult, UiStatementOutput};
use gpui_kit::{
    assets::IconName as LucideIcon,
    component::{
        button::{Button, ButtonVariants},
        label::Label,
        table::{Column, ColumnSort, DataTable, TableDelegate, TableEvent, TableState},
        tag::Tag,
        ActiveTheme as _, Disableable as _, Sizable as _,
    },
    div,
    gpui::prelude::FluentBuilder as _,
    px, AnyElement, App, AppContext as _, Context, Div, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Stateful, Styled as _, TextAlign, Window,
};

use super::{
    cell_inspector_view::{
        render_record_inspector_drawer, RecordInspectorEvent, RecordInspectorInput, ValueInspectorState,
    },
    export::{copy_cell_to_clipboard, copy_row_to_clipboard},
    export_rows::{in_screen_order, ExportRows},
    result_pager::ResultPages,
    result_sort::sorted_order,
    row_selection::{RowClick, RowSelection},
    table_data_table::{fitted_widths, GRID_HEADER_HEIGHT, GRID_ROW_HEIGHT},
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
        let page_size = self.active_tab().fetch_page_size.or(self.active_tab().query_row_limit);
        let page = self.active_tab_mut().pending_result_page.take();
        let table = cx.new(|cx| {
            let mut delegate = QueryResultTable::new(output, result_index);
            if let Some(saved) = self.active_tab().result_widths.get(&result_index) {
                delegate.restore_widths(saved);
            }
            delegate.set_filter(&filter_text);
            delegate.set_row_limit(page_size);
            if let Some(page) = page {
                delegate.go_to_page(page);
            }
            TableState::new(delegate, window, cx)
                .cell_selectable(true)
                .row_header(false)
                .row_selectable(false)
                .col_resizable(true)
        });
        let tab_id = self.active_tab().id.clone();
        let sub = cx.subscribe_in(&table, window, move |this, table, event: &TableEvent, window, cx| {
            if let TableEvent::ColumnWidthsChanged(widths) = event {
                if let Some(index) = this.tab_index(&tab_id) {
                    let saved = this.tabs[index].result_widths.entry(result_index).or_default();
                    table.update(cx, |table, _| table.delegate_mut().save_widths(widths, saved));
                }
                return;
            }
            this.handle_result_table_event(&tab_id, event, window, cx);
        });
        let tab_id = self.active_tab().id.clone();
        let resort = cx.observe(&table, move |this, table, cx| {
            if !table.update(cx, |table, _| table.delegate_mut().take_resorted()) {
                return;
            }
            if let Some(index) = this.tab_index(&tab_id) {
                this.tabs[index].selected_cell = None;
                this.record_inspector_row = None;
                table.update(cx, |table, cx| table.clear_selection(cx));
                cx.notify();
            }
        });
        let tab = self.active_tab_mut();
        tab.result_table_key = Some(key);
        tab.result_table = Some(table);
        tab.result_table_sub = Some(gpui_kit::Subscription::join(sub, resort));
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
            TableEvent::SelectCell(row, 0) => {
                self.tabs[tab_idx].selected_cell = Some((*row, 0));
                let click = RowClick::from_modifiers(window.modifiers(), cx);
                self.click_result_row(tab_idx, *row, click, cx);
                // Picking several rows is about the rows, not about one record.
                if click == RowClick::Replace && !self.export_panel_visible() {
                    self.record_inspector_row = Some(*row);
                }
                cx.notify();
            }
            TableEvent::SelectCell(row, col) => {
                self.tabs[tab_idx].selected_cell = Some((*row, *col - ROW_NUMBER_COLUMNS));
                if self.record_inspector_row.is_some() && !self.export_panel_visible() {
                    self.record_inspector_row = Some(*row);
                }
                cx.notify();
            }
            TableEvent::DoubleClickedCell(row, col) if *col >= ROW_NUMBER_COLUMNS => {
                let col = *col - ROW_NUMBER_COLUMNS;
                self.tabs[tab_idx].selected_cell = Some((*row, col));
                self.open_result_cell_inspector(*row, col, window, cx);
            }
            _ => {}
        }
    }

    fn click_result_row(&self, tab_idx: usize, display_row: usize, click: RowClick, cx: &mut Context<Self>) {
        let Some(table) = self.tabs[tab_idx].result_table.clone() else {
            return;
        };
        table.update(cx, |table, cx| {
            if let Some(row) = table.delegate().source_row_index(display_row) {
                table.delegate_mut().click_row(row, click);
                cx.notify();
            }
        });
    }

    pub(super) fn clear_result_row_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(table) = self.active_tab().result_table.clone() {
            table.update(cx, |table, cx| {
                table.delegate_mut().clear_row_selection();
                cx.notify();
            });
        }
        cx.notify();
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
        if let Err(reason) = check_copy_cells([&cell]) {
            self.push_toast(FeedbackLevel::Warning, "Cannot copy", reason);
            cx.notify();
            return;
        }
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
        if let Err(reason) = check_copy_cells(&row_cells) {
            self.push_toast(FeedbackLevel::Warning, "Cannot copy", reason);
            cx.notify();
            return;
        }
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

    pub(super) fn selected_result_set(&self) -> Option<&UiQueryResult> {
        self.selected_statement_output()?.result_set.as_ref()
    }

    fn selected_statement_output(&self) -> Option<&UiStatementOutput> {
        let tab = self.active_tab();
        let (output, index) = match tab.selected_pinned_result {
            Some(key) => {
                let pin = tab
                    .pinned_results
                    .iter()
                    .find(|pin| (pin.request_id, pin.statement_index) == key)?;
                (&pin.output, pin.statement_index)
            }
            None => (tab.output.as_ref()?, tab.selected_statement),
        };
        output.statements.get(index)
    }

    pub(super) fn render_result_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((_, output, index)) = self.active_result_data() else {
            return div().flex_1().into_any_element();
        };
        let Some(statement) = output.statements.get(index) else {
            return div().flex_1().into_any_element();
        };
        let has_rows = statement.result_set.is_some();
        if has_rows && !self.chart.visible {
            self.ensure_result_table(window, cx);
        }
        let body = self.render_statement_body(statement, window, cx);
        let footer = (has_rows && !self.chart.visible)
            .then(|| self.render_result_footer(cx))
            .flatten();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .min_w_0()
            .min_h_0()
            .child(body)
            .children(footer)
            .into_any_element()
    }

    pub(super) fn can_fetch_more_rows(&self) -> bool {
        let tab = self.active_tab();
        tab.selected_pinned_result.is_none()
            && tab.query_result_truncated
            && !tab.result_capped
            && tab.fetchable_query.is_some()
            && tab.running_request.is_none()
    }

    pub(super) fn render_pin_action(&self, cx: &Context<Self>) -> Button {
        let tab = self.active_tab();
        if let Some((request_id, statement_index)) = tab.selected_pinned_result {
            return Button::new("unpin-query-result")
                .ghost()
                .small()
                .icon(LucideIcon::PinOff)
                .tooltip("Unpin this result")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.unpin_result(request_id, statement_index);
                    cx.notify();
                }));
        }
        let already_pinned = tab.output_request.is_some_and(|request_id| {
            tab.pinned_results
                .iter()
                .any(|pin| pin.request_id == request_id && pin.statement_index == tab.selected_statement)
        });
        let limit_reached = tab.pinned_results.len() >= super::result_state::MAX_PINNED_RESULTS;
        Button::new("pin-query-result")
            .ghost()
            .small()
            .icon(LucideIcon::Pin)
            .disabled(already_pinned || tab.output_request.is_none() || limit_reached)
            .tooltip(if already_pinned {
                "This result is pinned"
            } else if limit_reached {
                "Maximum of five pinned results per query tab"
            } else {
                "Keep this result when the next query runs"
            })
            .on_click(cx.listener(|this, _, _, cx| {
                if this.pin_current_result().is_err() {
                    this.push_toast(
                        FeedbackLevel::Warning,
                        "Pin limit reached",
                        "Unpin or close a saved result before pinning another.",
                    );
                }
                cx.notify();
            }))
    }

    pub(super) fn render_record_toggle(&self, cx: &Context<Self>) -> Button {
        let default_row = self.active_tab().selected_cell.map_or(0, |(row, _)| row);
        Button::new("result-toggle-record")
            .ghost()
            .small()
            .icon(LucideIcon::PanelRight)
            .tooltip("Toggle Record View")
            .when(
                self.record_inspector_row.is_some() && !self.export_panel_visible(),
                |button| button.text_color(cx.theme().primary),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                // Both use the space beside the grid.
                if this.export_panel_visible() {
                    this.close_export_panel(window, cx);
                    this.record_inspector_row = None;
                }
                this.record_inspector_row = match this.record_inspector_row {
                    Some(_) => None,
                    None => Some(default_row),
                };
                cx.notify();
            }))
    }

    pub(super) fn render_chart_toggle(&self, cx: &Context<Self>) -> Button {
        let (icon, tooltip) = if self.chart.visible {
            (LucideIcon::Table, "Show the rows")
        } else {
            (LucideIcon::ChartPie, "Show a chart")
        };
        Button::new("toggle-chart")
            .ghost()
            .small()
            .icon(icon)
            .tooltip(tooltip)
            .on_click(cx.listener(|this, _, _, cx| {
                this.chart.visible = !this.chart.visible;
                cx.notify();
            }))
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

    pub(super) fn render_selection_actions(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let row = div().flex().items_center();
        let Some((sel_row, sel_col)) = self.active_tab().selected_cell else {
            return row;
        };
        row.child(
            Button::new("result-copy-cell")
                .ghost()
                .small()
                .icon(LucideIcon::Copy)
                .label("Cell")
                .tooltip("Copy selected cell")
                .on_click(cx.listener(|this, _, _, cx| this.copy_selected_result_cell(cx))),
        )
        .child(
            Button::new("result-copy-row")
                .ghost()
                .small()
                .label("Row")
                .tooltip("Copy selected row (TSV)")
                .on_click(cx.listener(|this, _, _, cx| this.copy_selected_result_row(cx))),
        )
        .child(
            Button::new("result-inspect-cell")
                .ghost()
                .small()
                .icon(LucideIcon::Maximize2)
                .label("Inspect")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_result_cell_inspector(sel_row, sel_col, window, cx);
                })),
        )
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
            .mx_4()
            .my_2()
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
        if let Some(result) = &statement.result_set {
            if self.chart.visible {
                return self.render_result_chart_panel(result, window, cx);
            }
            if let Some(table) = &self.active_tab().result_table {
                let grid = div().flex_1().min_w_0().min_h_0().child(
                    DataTable::new(table)
                        .with_size(px(GRID_ROW_HEIGHT))
                        .header_row_height(px(GRID_HEADER_HEIGHT))
                        .stripe(true)
                        .bordered(false),
                );
                let drawer = self.render_result_record_drawer(table, cx);
                return div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(grid)
                    .children(drawer)
                    .into_any_element();
            }
        }
        div()
            .flex_1()
            .min_h_0()
            .p_4()
            .child(Label::new(statement_summary(statement)).text_color(cx.theme().muted_foreground))
            .into_any_element()
    }

    fn render_result_record_drawer(
        &self,
        table: &gpui_kit::Entity<TableState<QueryResultTable>>,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        if self.export_panel_visible() {
            return None;
        }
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

pub(super) type ManualWidths = std::collections::HashMap<usize, (String, Pixels)>;

pub(super) struct QueryResultTable {
    widths: Vec<Pixels>,
    output: Rc<UiQueryExecutionOutput>,
    result_index: usize,
    order: Option<Vec<usize>>,
    sort: Option<(usize, bool)>,
    filter: String,
    visible_indices: Option<Vec<usize>>,
    pages: ResultPages,
    selection: RowSelection,
    resorted: bool,
}

impl QueryResultTable {
    pub(super) fn new(output: Rc<UiQueryExecutionOutput>, result_index: usize) -> Self {
        let widths = output
            .statements
            .get(result_index)
            .and_then(|statement| statement.result_set.as_ref())
            .map(|result| fitted_widths(result).collect())
            .unwrap_or_default();
        Self {
            widths,
            output,
            result_index,
            order: None,
            sort: None,
            filter: String::new(),
            visible_indices: None,
            pages: ResultPages::new(None),
            selection: RowSelection::default(),
            resorted: false,
        }
    }

    fn restore_widths(&mut self, saved: &ManualWidths) {
        for (&index, (name, width)) in saved {
            if self
                .result()
                .and_then(|result| result.columns.get(index))
                .is_some_and(|column| column.name == *name)
            {
                self.widths[index] = *width;
            }
        }
    }

    fn save_widths(&mut self, widths: &[Pixels], saved: &mut ManualWidths) {
        for (index, &width) in widths
            .iter()
            .skip(ROW_NUMBER_COLUMNS)
            .take(self.widths.len())
            .enumerate()
        {
            if self.widths[index] != width {
                let Some(column) = self.result().and_then(|result| result.columns.get(index)) else {
                    continue;
                };
                saved.insert(index, (column.name.clone(), width));
                self.widths[index] = width;
            }
        }
    }

    pub(super) fn pages(&self) -> ResultPages {
        self.pages
    }

    pub(super) fn set_row_limit(&mut self, limit: Option<u64>) {
        self.pages = ResultPages::new(limit);
    }

    /// Whether the row order changed since the last call. Selections are display rows, so they
    /// point at other records once it has.
    pub(super) fn take_resorted(&mut self) -> bool {
        std::mem::take(&mut self.resorted)
    }

    pub(super) fn go_to_page(&mut self, page: usize) {
        let rows = self.filtered_rows_count().unwrap_or(0);
        self.pages.go_to(page, rows);
    }

    pub(super) fn set_sort(&mut self, sort: Option<(usize, bool)>) {
        self.resorted |= self.sort != sort;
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
            if let Some(row) = self.ordered_index(i).and_then(|index| result.rows.get(index)) {
                rows.push(row.clone());
            }
        }
        Some((result.columns.clone(), rows))
    }

    /// A selected row that the filter hides would be exported without being seen.
    pub(super) fn set_filter(&mut self, query: &str) {
        self.filter = query.trim().to_ascii_lowercase();
        self.pages.page = 0;
        self.selection.clear();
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

    /// Fetched row at a position of the sorted and filtered rows, across pages.
    fn ordered_index(&self, position: usize) -> Option<usize> {
        if let Some(visible) = &self.visible_indices {
            return visible.get(position).copied();
        }
        self.order
            .as_ref()
            .map_or(Some(position), |order| order.get(position).copied())
    }

    pub(super) fn click_row(&mut self, row: usize, click: RowClick) {
        let mut selection = std::mem::take(&mut self.selection);
        let shown = self.shown_order();
        selection.click(
            row,
            click,
            |row| match shown {
                Some(shown) => shown.iter().position(|index| *index == row),
                None => Some(row),
            },
            |position| self.ordered_index(position),
        );
        self.selection = selection;
    }

    pub(super) fn clear_row_selection(&mut self) {
        self.selection.clear();
    }

    pub(super) fn selected_rows_count(&self) -> usize {
        self.selection.len()
    }

    fn shown_order(&self) -> Option<&[usize]> {
        self.visible_indices.as_deref().or(self.order.as_deref())
    }

    /// Rows an export can choose from; `total` and `complete` are the tab's to fill in.
    pub(super) fn export_rows(
        &self,
        total: Option<u64>,
        complete: Result<UiExportSource, &'static str>,
    ) -> Option<ExportRows<'_>> {
        let result = self.result()?;
        Some(ExportRows {
            result,
            order: self.order.as_deref(),
            matching: self.visible_indices.as_deref(),
            selected: in_screen_order(self.selection.rows(), self.shown_order(), result.rows.len()),
            explicit: false,
            total,
            complete,
        })
    }

    fn page_range(&self) -> std::ops::Range<usize> {
        self.pages.range(self.filtered_rows_count().unwrap_or(0))
    }

    /// Fetched row behind a row of the page on screen.
    pub(super) fn source_row_index(&self, display_row: usize) -> Option<usize> {
        self.ordered_index(self.page_range().start + display_row)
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

    pub(super) fn total_rows_count(&self) -> Option<usize> {
        self.result().map(|r| r.rows.len())
    }

    pub(super) fn filtered_rows_count(&self) -> Option<usize> {
        self.visible_indices
            .as_ref()
            .map(Vec::len)
            .or_else(|| self.total_rows_count())
    }
}

/// The grid shows a row number before the result's own columns.
const ROW_NUMBER_COLUMNS: usize = 1;

impl TableDelegate for QueryResultTable {
    fn columns_count(&self, _: &App) -> usize {
        self.result()
            .map_or(0, |result| result.columns.len() + ROW_NUMBER_COLUMNS)
    }

    fn rows_count(&self, _: &App) -> usize {
        self.page_range().len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let Some(data_ix) = col_ix.checked_sub(ROW_NUMBER_COLUMNS) else {
            let digits = self
                .total_rows_count()
                .unwrap_or_default()
                .checked_ilog10()
                .unwrap_or_default()
                + 1;
            let width = px(2. * scale::SPACE_SM + digits.max(3) as f32 * scale::GRID_HEADER_CHAR_WIDTH)
                .min(tokens::query_row_number_width());
            return Column::new("row-number", "#")
                .width(width)
                .min_width(width)
                .p_0()
                .fixed_left()
                .resizable(false)
                .movable(false);
        };
        let Some(column) = self.result().and_then(|result| result.columns.get(data_ix)) else {
            return Column::new(format!("column-{data_ix}"), "Column");
        };
        let width = self.widths.get(data_ix).copied().unwrap_or_else(|| {
            if is_temporal_column(&column.data_type) {
                tokens::query_temporal_column_width()
            } else {
                tokens::query_column_width()
            }
        });
        let numeric = is_numeric_column(&column.data_type);
        let mut column = Column::new(format!("column-{data_ix}"), column.name.clone())
            .width(width)
            .min_width(px(scale::GRID_HEADER_PADDING))
            .p_0();
        if numeric {
            column.align = TextAlign::Right;
        }
        column.sort(match self.sort {
            Some((sorted, descending)) if sorted == data_ix => {
                if descending {
                    ColumnSort::Descending
                } else {
                    ColumnSort::Ascending
                }
            }
            _ => ColumnSort::Default,
        })
    }

    fn render_th(&mut self, col_ix: usize, _: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        let header = div().flex().size_full().min_w_0().text_size(tokens::text_caption());
        let column = col_ix
            .checked_sub(ROW_NUMBER_COLUMNS)
            .and_then(|data_ix| self.result()?.columns.get(data_ix));
        let Some(column) = column else {
            return header
                .items_center()
                .pr_2()
                .justify_end()
                .text_color(cx.theme().muted_foreground)
                .child("#");
        };
        let numeric = is_numeric_column(&column.data_type);
        header
            .pl_1p5()
            .flex_col()
            .justify_center()
            .when(numeric, |header| header.items_end())
            .when(!numeric, |header| header.items_start())
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_size(tokens::text_ui())
                    .text_color(cx.theme().foreground)
                    .font_weight(FontWeight::MEDIUM)
                    .child(column.name.clone()),
            )
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_size(tokens::text_badge())
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(cx.theme().muted_foreground)
                    .child(column.data_type.to_ascii_lowercase()),
            )
    }

    fn perform_sort(&mut self, col_ix: usize, sort: ColumnSort, _: &mut Window, cx: &mut Context<TableState<Self>>) {
        let Some(data_ix) = col_ix.checked_sub(ROW_NUMBER_COLUMNS) else {
            return;
        };
        self.set_sort(match sort {
            ColumnSort::Ascending => Some((data_ix, false)),
            ColumnSort::Descending => Some((data_ix, true)),
            ColumnSort::Default => None,
        });
        cx.notify();
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        match col_ix.checked_sub(ROW_NUMBER_COLUMNS) {
            Some(data_ix) => self.render_value(row_ix, data_ix, cx),
            None => render_row_number(self.page_range().start + row_ix + 1, self.is_selected(row_ix), cx),
        }
    }

    fn render_tr(&mut self, row_ix: usize, _: &mut Window, cx: &mut Context<TableState<Self>>) -> Stateful<Div> {
        div()
            .id(("result-row", row_ix))
            .when(self.is_selected(row_ix), |row| row.bg(cx.theme().primary.alpha(0.14)))
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &gpui_kit::App) -> Option<gpui_kit::SharedString> {
        let Some(data_ix) = col_ix.checked_sub(ROW_NUMBER_COLUMNS) else {
            return Some((self.page_range().start + row_ix + 1).to_string().into());
        };
        self.row(row_ix)
            .and_then(|row| row.get(data_ix))
            .map(cell_text)
            .map(Into::into)
    }
}

impl QueryResultTable {
    fn is_selected(&self, display_row: usize) -> bool {
        self.source_row_index(display_row)
            .is_some_and(|row| self.selection.contains(row))
    }

    fn render_value(&self, row_ix: usize, data_ix: usize, cx: &App) -> AnyElement {
        let Some(cell) = self.row(row_ix).and_then(|row| row.get(data_ix)) else {
            return div().into_any_element();
        };
        let data_type = self
            .result()
            .and_then(|result| result.columns.get(data_ix))
            .map(|column| column.data_type.as_str());
        match cell {
            UiCell::Text(value) if data_type.is_some_and(is_temporal_column) => div()
                .flex()
                .items_center()
                .size_full()
                .px_2()
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(cx.theme().cyan)
                .truncate()
                .child(value.clone())
                .into_any_element(),
            _ => render_typed_grid_cell(cell, cx),
        }
    }
}

fn render_row_number(number: usize, selected: bool, cx: &App) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_end()
        .size_full()
        .px_2()
        .text_size(tokens::text_caption())
        .font_family(cx.theme().mono_font_family.clone())
        .text_color(if selected {
            cx.theme().blue
        } else {
            cx.theme().muted_foreground
        })
        .when(selected, |cell| cell.border_l_2().border_color(cx.theme().blue))
        .child(number.to_string())
        .into_any_element()
}

pub(super) fn is_temporal_column(data_type: &str) -> bool {
    let name = data_type.trim().to_ascii_uppercase();
    name.starts_with("TIMESTAMP") || name.starts_with("DATE") || name == "TIME" || name.starts_with("TIME ")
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

pub(super) fn check_copy_cells<'a>(cells: impl IntoIterator<Item = &'a UiCell>) -> Result<(), &'static str> {
    if cells.into_iter().any(UiCell::is_truncated) {
        return Err("Some values were truncated for display. Export the complete result instead.");
    }
    Ok(())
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

pub(super) fn statement_has_output(statement: &UiStatementOutput) -> bool {
    statement.result_set.is_some() || statement.affected_rows.is_some() || statement.error.is_some()
}

fn statement_summary(statement: &UiStatementOutput) -> String {
    if statement.result_set.is_some() {
        "Loading result…".to_owned()
    } else if statement.affected_rows.is_some() {
        "Statement completed".to_owned()
    } else if statement.error.is_some() {
        format!("Statement {} failed", statement.statement_index + 1)
    } else {
        statement
            .message
            .clone()
            .unwrap_or_else(|| "Statement completed".to_owned())
    }
}
