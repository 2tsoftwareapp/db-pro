use db_pro_core::application::result_export::{format_clipboard_cell, parse_clipboard_field, ExportCell};
use db_pro_protocol::{RequestId, UiCommand, UiEvent, UiQueryResult, UiTableInfo};
use gpui_kit::component::{
    input::{InputEvent, InputState},
    table::{TableDelegate as _, TableEvent, TableState},
};
use gpui_kit::{App, AppContext as _, ClipboardItem, Context, Entity, Focusable as _, Subscription, Window};

use super::cell_inspector_view::ValueInspectorState;
use super::export::format_copy_cell;
use super::results_view::{check_copy_cells, row_matches_filter};
use super::row_selection::RowClick;
use super::table_columns::HiddenColumns;
use super::table_data_cells::InlineEditor;
use super::table_data_edit::{review::RowState, TableDataEdit};
use super::table_data_grid::GridSelection;
use super::table_data_profile_view::{create_profile_table_state, TableProfileTable};
use super::table_ddl::TableDdl;
use super::table_pages::TablePages;
use super::table_tabs::TableTabKey;
use super::{
    table_data_filter::TableDataFilterState,
    table_data_table::{ColumnWidths, TableDataRows},
    QueryWorkbench,
};
use crate::app::notifications::FeedbackLevel;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum TablePreviewMode {
    #[default]
    Data,
    Record,
    /// Read-only, for a view or materialized view, which `Properties` does not cover.
    Structure,
    /// Base table only: edit columns, constraints, keys, indexes, triggers and privileges.
    Properties,
    /// View / materialized view only: edit the SQL body.
    Definition,
    /// Materialized view only: refresh it.
    Refresh,
    Ddl,
    Profile,
}

impl TablePreviewMode {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Data => "Data",
            Self::Record => "Record",
            Self::Ddl => "DDL",
            Self::Profile => "Profile",
            Self::Structure => "Structure",
            Self::Properties => "Properties",
            Self::Definition => "Definition",
            Self::Refresh => "Refresh",
        }
    }
}

pub(super) struct TableDataPreview {
    pub(super) page_size: u64,
    pub(super) schema: String,
    pub(super) table: String,
    pub(super) request_id: Option<RequestId>,
    request_total_key: Option<TableDataTotalKey>,
    request_known_total: Option<u64>,
    pub(super) cached_total: Option<(TableDataTotalKey, u64)>,
    pub(super) result: Option<UiQueryResult>,
    pub(super) total_rows: u64,
    pub(super) offset: u64,
    pub(super) error: Option<String>,
    /// The grid once it shows the current rows and staged changes; `None` asks for an update.
    pub(super) table_state: Option<Entity<TableState<TableDataRows>>>,
    pub(super) profile_table: Option<Entity<TableState<TableProfileTable>>>,
    pub(super) quick_filter: Entity<InputState>,
    pub(super) _quick_filter_sub: Subscription,
    pub(super) filter: TableDataFilterState,
    pub(super) table_info_request: Option<RequestId>,
    pub(super) table_info: Option<UiTableInfo>,
    pub(super) table_info_error: Option<String>,
    pub(super) ddl: TableDdl,
    pub(super) view_definition: Option<super::table_view_definition::ViewDefinitionEditor>,
    pub(super) matview_refresh: Option<super::table_matview_refresh::MatviewRefresh>,
    pub(super) mode: TablePreviewMode,
    pub(super) record_view_row: usize,
    pub(super) edit: TableDataEdit,
    pub(super) properties: super::table_properties::TablePropertiesState,
    pub(super) selection: GridSelection,
    grid: Option<(Entity<TableState<TableDataRows>>, Subscription)>,
    /// Another page was asked for since the grid last changed its rows.
    grid_shows_old_page: bool,
    column_widths: ColumnWidths,
    pub(super) hidden_columns: HiddenColumns,
    /// The filter boxes do not know the loaded table structure yet.
    filter_columns_stale: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TableDataTotalKey {
    connection_id: String,
    schema: String,
    table: String,
    condition: Option<db_pro_protocol::UiRowCondition>,
}

fn reusable_table_total(cached: Option<&(TableDataTotalKey, u64)>, requested: &TableDataTotalKey) -> Option<u64> {
    cached.filter(|(key, _)| key == requested).map(|(_, total)| *total)
}

impl TableDataPreview {
    fn new(
        schema: String,
        table: String,
        filter: TableDataFilterState,
        window: &mut Window,
        cx: &mut Context<QueryWorkbench>,
    ) -> Self {
        let quick_filter = cx.new(|cx| InputState::new(window, cx).placeholder("Search loaded rows…"));
        let quick_filter_sub = cx.subscribe(&quick_filter, |workbench, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                workbench.sync_table_preview_quick_filter(cx);
                cx.notify();
            }
        });
        Self {
            page_size: 50,
            schema,
            table,
            request_id: None,
            request_total_key: None,
            request_known_total: None,
            cached_total: None,
            result: None,
            total_rows: 0,
            offset: 0,
            error: None,
            table_state: None,
            profile_table: None,
            quick_filter,
            _quick_filter_sub: quick_filter_sub,
            filter,
            table_info_request: None,
            table_info: None,
            table_info_error: None,
            ddl: TableDdl::default(),
            view_definition: None,
            matview_refresh: None,
            mode: TablePreviewMode::Data,
            record_view_row: 0,
            edit: TableDataEdit::new(),
            properties: super::table_properties::TablePropertiesState::default(),
            selection: GridSelection::default(),
            grid: None,
            grid_shows_old_page: false,
            column_widths: ColumnWidths::default(),
            hidden_columns: HiddenColumns::default(),
            filter_columns_stale: false,
        }
    }

    /// Positions of the columns on screen, left to right.
    pub(super) fn visible_columns(&self) -> Vec<usize> {
        let keys = self
            .table_info
            .as_ref()
            .and_then(|info| info.primary_key.as_deref())
            .unwrap_or_default();
        self.result.as_ref().map_or_else(Vec::new, |result| {
            self.hidden_columns.shown_with_keys(&result.columns, keys)
        })
    }

    pub(super) fn pages(&self) -> TablePages {
        TablePages {
            offset: self.offset,
            page_size: self.page_size,
            total_rows: self.total_rows,
        }
    }

    pub(super) fn sync_filter_columns(&mut self, cx: &mut App) {
        if !std::mem::take(&mut self.filter_columns_stale) {
            return;
        }
        if let Some(info) = &self.table_info {
            self.filter.set_columns(&info.columns, cx);
        }
    }

    /// Whether the keyboard is in the grid itself or its open cell, not in a menu over it.
    pub(super) fn grid_focused(&self, window: &Window, cx: &App) -> bool {
        let in_grid = self
            .grid
            .as_ref()
            .is_some_and(|(grid, _)| grid.focus_handle(cx).is_focused(window));
        in_grid || self.edit.editor_focused(window, cx)
    }

    /// Whether the keyboard is in a text box above or below the grid.
    pub(super) fn filter_box_focused(&self, window: &Window, cx: &App) -> bool {
        [&self.filter.where_input, &self.filter.order_input, &self.quick_filter]
            .into_iter()
            .any(|input| input.focus_handle(cx).is_focused(window))
    }
}

pub(super) fn visible_preview_rows(preview: &TableDataPreview, cx: &App) -> Vec<usize> {
    if let Some(table) = &preview.table_state {
        let delegate = table.read(cx).delegate();
        return (0..delegate.visible_rows_count())
            .filter_map(|row| delegate.actual_row_index(row))
            .collect();
    }
    let query = preview.quick_filter.read(cx).value().trim().to_ascii_lowercase();
    preview
        .result
        .as_ref()
        .map_or_else(Vec::new, |result| filtered_preview_indices(result, &query))
}

fn filtered_preview_indices(result: &UiQueryResult, query: &str) -> Vec<usize> {
    result
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| query.is_empty() || row_matches_filter(row, query))
        .map(|(index, _)| index)
        .collect()
}

impl QueryWorkbench {
    pub(super) fn open_table_preview(
        &mut self,
        schema: String,
        table: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_table_rows((schema, table), None, window, cx);
    }

    /// Opens a table, or brings its tab to the front. `filter` replaces the tab's WHERE text.
    pub(super) fn open_table_rows(
        &mut self,
        key: TableTabKey,
        filter: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.table_tab_order.contains(&key) {
            if self.activate_table_tab(&key) {
                if let Some(filter) = filter {
                    self.set_table_preview_mode(TablePreviewMode::Data);
                    self.set_table_preview_filter(filter, window, cx);
                }
            }
            return;
        }
        let (schema, table) = key.clone();
        if self
            .tabs
            .iter()
            .any(|tab| tab.running_request.is_some() || tab.in_transaction || tab.pending_transaction.is_some())
        {
            self.active_tab_mut().error = Some(
                "Finish running queries and commit or roll back open transactions before browsing table data."
                    .to_owned(),
            );
            return;
        }
        if !self.park_table_preview("Submit or revert the staged changes before opening another table") {
            return;
        }
        let columns = self
            .active_tab()
            .query_schema
            .summary
            .as_ref()
            .and_then(|summary| {
                summary
                    .table_details
                    .iter()
                    .find(|item| item.schema == schema && item.name == table)
            })
            .map(|item| item.columns.clone())
            .unwrap_or_default();
        let mut filter_state = TableDataFilterState::new(&self.connection.driver, &table, &columns, window, cx);
        if let Some(filter) = filter {
            filter_state.open_with(filter, window, cx);
        }
        let mut preview = TableDataPreview::new(schema, table, filter_state, window, cx);
        preview.page_size = crate::app::preferences::page_size(cx);
        self.table_tab_order.push(key);
        self.table_preview = Some(preview);
        self.load_table_preview_info();
        self.load_table_preview_page();
    }

    /// Leaves the table view for the query tab underneath; the table stays open as a tab.
    pub(super) fn close_table_preview(&mut self) {
        self.park_table_preview("Submit or revert the staged changes before leaving this table");
    }

    fn load_table_preview_info(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        preview.table_info_error = None;
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::LoadTableInfo {
            request_id,
            connection_id: self.connection.id.clone(),
            schema: preview.schema.clone(),
            table: preview.table.clone(),
        };
        match self.bridge.send(command) {
            Ok(()) => preview.table_info_request = Some(request_id),
            Err(_) => preview.table_info_error = Some("Runtime command channel is closed".to_owned()),
        }
    }

    pub(super) fn reload_table_preview(&mut self) {
        if self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.edit.blocks_reload())
        {
            return;
        }
        if let Some(preview) = &mut self.table_preview {
            preview.cached_total = None;
        }
        self.load_table_preview_info();
        self.load_table_preview_page();
    }

    pub(super) fn set_table_preview_mode(&mut self, mode: TablePreviewMode) {
        if let Some(preview) = &mut self.table_preview {
            if mode == TablePreviewMode::Record {
                preview.record_view_row = preview.edit.selected_cell().map_or(0, |(row, _)| row);
            }
            preview.mode = mode;
        }
        self.ensure_table_ddl();
        self.ensure_table_properties();
    }

    pub(super) fn sync_table_preview_quick_filter(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let query = preview.quick_filter.read(cx).value().to_string();
        if let Some(table) = preview.table_state.clone() {
            table.update(cx, |table, cx| {
                table.delegate_mut().set_filter(&query);
                // Ticks go too: a bulk action must not reach rows the search hides.
                table.delegate_mut().set_selection(GridSelection::default());
                table.clear_selection(cx);
            });
        }
        preview.edit.reset_selection();
        preview.selection.clear();
        preview.record_view_row = visible_preview_rows(preview, cx).first().copied().unwrap_or(0);
    }

    pub(super) fn open_table_preview_cell_inspector(
        &mut self,
        row: usize,
        col: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((column, cell)) = self.selected_preview_cell_data(row, col, cx) else {
            return;
        };
        let truncated = cell.is_truncated();
        let mut state = ValueInspectorState::open(row, col, &column, cell, truncated);
        state.ensure_editor(window, cx);
        self.value_inspector = Some(state);
        cx.notify();
    }

    pub(super) fn copy_table_preview_selection(&mut self, include_headers: bool, cx: &mut App) {
        let Some(preview) = self.table_preview.as_ref() else {
            return;
        };
        let result = preview
            .table_state
            .as_ref()
            .map(|table| table.read(cx).delegate().result())
            .or(preview.result.as_ref());
        let Some(result) = result else {
            return;
        };
        let mut coordinates = preview.selection.coordinates(result.columns.len());
        if coordinates.is_empty() {
            if let Some((row, column)) = preview.edit.selected_cell() {
                coordinates.push((row, column));
            }
        }
        let shown = preview.visible_columns();
        let Some((min_row, max_row, min_column, max_column)) = coordinate_bounds(&coordinates, &shown) else {
            return;
        };
        let visible_rows = visible_preview_rows(preview, cx)
            .into_iter()
            .collect::<std::collections::HashSet<_>>();
        let columns = &shown[min_column..=max_column];
        let mut rows = Vec::new();
        if include_headers {
            rows.push(
                columns
                    .iter()
                    .map(|column| format_clipboard_cell(&ExportCell::Text(&result.columns[*column].name)))
                    .collect::<Vec<_>>(),
            );
        }
        for row_index in min_row..=max_row {
            if !visible_rows.contains(&row_index) {
                continue;
            }
            let cells = columns.iter().map(|&column| {
                if !preview.selection.is_empty() && !preview.selection.contains(row_index, column) {
                    return None;
                }
                result.rows.get(row_index)?.get(column)
            });
            if let Err(reason) = check_copy_cells(cells.clone().flatten()) {
                self.push_toast(FeedbackLevel::Warning, "Cannot copy", reason);
                return;
            }
            rows.push(
                cells
                    .map(|cell| cell.map_or_else(String::new, format_copy_cell))
                    .collect(),
            );
        }
        cx.write_to_clipboard(ClipboardItem::new_string(encode_preview_tsv(&rows)));
    }

    pub(super) fn paste_table_preview_cells(&mut self, text: &str, cx: &App) {
        let values = super::table_data_grid::parse_tsv(text);
        if values.is_empty() {
            return;
        }
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some((row, column)) = preview.edit.selected_cell() else {
            return;
        };
        if self.connection.readonly || !preview.edit.accepts_changes() || preview.edit.has_open_draft() {
            return;
        }
        // Pasted cells land on what is on screen, never on hidden columns or filtered rows.
        let from = |shown: Vec<usize>, start: usize| -> Vec<usize> {
            shown.into_iter().skip_while(|position| *position != start).collect()
        };
        let rows = from(visible_preview_rows(preview, cx), row);
        let columns = from(preview.visible_columns(), column);
        let (Some(result), Some(info)) = (preview.result.as_ref(), preview.table_info.as_ref()) else {
            preview.edit.error = Some("Table data or structure is still loading".to_owned());
            return;
        };
        match stage_preview_paste(&mut preview.edit, result, info, &rows, &columns, &values) {
            Ok(()) => {
                preview.table_state = None;
                preview.edit.error = None;
            }
            Err(error) => preview.edit.error = Some(error),
        }
    }

    fn selected_preview_cell_data(
        &self,
        row: usize,
        col: usize,
        cx: &App,
    ) -> Option<(db_pro_protocol::UiColumn, db_pro_protocol::UiCell)> {
        let preview = self.table_preview.as_ref()?;
        if let Some(table) = &preview.table_state {
            let result = table.read(cx).delegate().result();
            let column = result.columns.get(col)?.clone();
            let cell = result.rows.get(row)?.get(col)?.clone();
            return Some((column, cell));
        }
        let result = preview.result.as_ref()?;
        let column = result.columns.get(col)?.clone();
        let cell = result.rows.get(row)?.get(col)?.clone();
        Some((column, cell))
    }

    pub(super) fn load_table_preview_page(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.edit.is_pending() {
            return;
        }
        preview.edit.close_delete_confirmation();
        let request_id = self.bridge.next_request_id();
        let condition = preview.filter.condition().cloned();
        let total_key = TableDataTotalKey {
            connection_id: self.connection.id.clone(),
            schema: preview.schema.clone(),
            table: preview.table.clone(),
            condition: condition.clone(),
        };
        let known_total = reusable_table_total(preview.cached_total.as_ref(), &total_key);
        let command = UiCommand::LoadTableData {
            request_id,
            connection_id: self.connection.id.clone(),
            schema: preview.schema.clone(),
            table: preview.table.clone(),
            limit: preview.page_size,
            offset: preview.offset,
            condition,
            sorts: preview.filter.load_order(),
            known_total,
        };
        preview.error = None;
        preview.result = None;
        preview.table_state = None;
        preview.profile_table = None;
        preview.grid_shows_old_page = true;
        preview.edit.reset_selection();
        preview.selection.clear();
        match self.bridge.send(command) {
            Ok(()) => {
                preview.request_id = Some(request_id);
                preview.request_total_key = Some(total_key);
                preview.request_known_total = known_total;
            }
            Err(_) => {
                preview.request_id = None;
                preview.request_total_key = None;
                preview.request_known_total = None;
                preview.cached_total = None;
                preview.error = Some("Runtime command channel is closed".to_owned());
            }
        }
    }

    /// Routes to the handlers that own a whole side-view of the table (edits, staged SQL,
    /// view/materialized-view definitions, properties), ahead of the plain data-grid events.
    fn on_table_preview_side_view_event(&mut self, event: &UiEvent) -> bool {
        self.handle_table_changes_applied(event)
            || self.handle_table_changes_failed(event)
            || self.handle_staged_sql_event(event)
            || self.handle_table_fill_event(event)
            || self.handle_conflicting_row_event(event)
            || self.on_view_definition_event(event)
            || self.on_matview_refresh_event(event)
            || self.on_table_properties_event(event)
    }

    pub(super) fn on_active_table_preview_event(&mut self, event: &UiEvent) -> bool {
        if self.on_table_preview_side_view_event(event) {
            return true;
        }
        let mut reload_clamped_page = false;
        let handled = {
            let Some(preview) = &mut self.table_preview else {
                return false;
            };
            match event {
                UiEvent::TableInfoLoaded { request_id, table_info }
                    if preview.table_info_request == Some(*request_id) =>
                {
                    preview.table_info_request = None;
                    preview.table_info = Some(table_info.clone());
                    preview.filter_columns_stale = true;
                    preview.table_info_error = None;
                    if preview.result.is_some() {
                        preview.table_state = None;
                    }
                    true
                }
                UiEvent::TableDataLoaded {
                    request_id,
                    result,
                    total_rows,
                } if preview.request_id == Some(*request_id) => {
                    let retry_with_count =
                        result.rows.is_empty() && preview.offset > 0 && preview.request_known_total.is_some();
                    let total_key = preview.request_total_key.take();
                    preview.request_known_total = None;
                    if retry_with_count {
                        preview.request_id = None;
                        preview.cached_total = None;
                        reload_clamped_page = true;
                    } else {
                        reload_clamped_page = apply_table_data_loaded(preview, result, *total_rows);
                        preview.cached_total = total_key.map(|key| (key, *total_rows));
                    }
                    true
                }
                _ if preview.ddl.on_event(event) => true,
                UiEvent::QueryFailed { request_id, message } if preview.table_info_request == Some(*request_id) => {
                    preview.table_info_request = None;
                    preview.table_info_error = Some(message.clone());
                    true
                }
                UiEvent::QueryFailed { request_id, message } if preview.request_id == Some(*request_id) => {
                    preview.request_id = None;
                    preview.request_total_key = None;
                    preview.request_known_total = None;
                    preview.cached_total = None;
                    preview.error = Some(message.clone());
                    true
                }
                _ => false,
            }
        };
        if reload_clamped_page {
            self.load_table_preview_page();
        }
        handled
    }

    /// A statement run from anywhere may have added or removed rows, so no open table may keep
    /// reusing its total.
    pub(super) fn forget_table_totals(&mut self, event: &UiEvent) {
        if !matches!(
            event,
            UiEvent::QueryCompleted { .. }
                | UiEvent::QueryMultiCompleted { .. }
                | UiEvent::QueryFailedDetailed { .. }
                | UiEvent::QueryCancelled { .. }
        ) {
            return;
        }
        for preview in self.table_preview.iter_mut().chain(self.parked_previews.iter_mut()) {
            preview.cached_total = None;
        }
    }

    fn handle_table_changes_applied(&mut self, event: &UiEvent) -> bool {
        let UiEvent::OperationCompleted { request_id, operation } = event else {
            return false;
        };
        let Some(preview) = &mut self.table_preview else {
            return false;
        };
        if preview.edit.apply_request != Some(*request_id) || operation != "table-changes.applied" {
            return false;
        }
        let sent = preview.edit.staged_summary();
        let table = format!("{}.{}", preview.schema, preview.table);
        preview.edit.clear();
        preview.cached_total = None;
        preview.table_state = None;
        preview.profile_table = None;
        self.push_toast(FeedbackLevel::Success, "Changes saved", format!("{sent} in {table}."));
        self.load_table_preview_page();
        true
    }

    fn handle_table_changes_failed(&mut self, event: &UiEvent) -> bool {
        let UiEvent::TableChangesFailed {
            request_id,
            code,
            message,
            rolled_back,
            statement_index,
            ..
        } = event
        else {
            return false;
        };
        let Some(preview) = &mut self.table_preview else {
            return false;
        };
        if preview.edit.apply_request != Some(*request_id) {
            return false;
        }
        preview.edit.apply_request = None;
        preview.edit.outcome_unknown = !rolled_back;
        preview.cached_total = None;
        preview.edit.refreshed_after_unknown = false;
        let conflicts = *rolled_back && code == "CONFLICT" && preview.edit.mark_conflict(*statement_index);
        preview.edit.error = match (conflicts, *rolled_back) {
            (true, _) => None,
            (false, true) => Some(message.clone()),
            (false, false) => Some(format!(
                "{message}. Reload the live rows before discarding these staged changes."
            )),
        };
        preview.table_state = None;
        preview.profile_table = None;
        if conflicts {
            self.load_conflicting_row();
        } else if !rolled_back {
            self.load_table_preview_page();
        }
        true
    }
}

#[cfg(test)]
#[path = "tests/table_data_preview_tests.rs"]
mod tests;

pub(super) fn apply_table_data_loaded(preview: &mut TableDataPreview, result: &UiQueryResult, total_rows: u64) -> bool {
    let last_page_offset = total_rows.saturating_sub(1) / preview.page_size * preview.page_size;
    preview.request_id = None;
    if total_rows > 0 && preview.offset > last_page_offset {
        preview.offset = last_page_offset;
        preview.result = None;
        preview.table_state = None;
        preview.profile_table = None;
        return true;
    }
    if total_rows == 0 {
        preview.offset = 0;
    }
    preview.column_widths.fit(result);
    preview.result = Some(result.clone());
    preview.profile_table = None;
    preview.total_rows = total_rows;
    preview.error = None;
    if preview.edit.outcome_unknown {
        preview.edit.refreshed_after_unknown = true;
        preview.edit.error = None;
    }
    false
}

pub(super) fn ensure_table_state(
    preview: &mut TableDataPreview,
    read_only: bool,
    window: &mut Window,
    cx: &mut Context<QueryWorkbench>,
) {
    if preview.mode == TablePreviewMode::Profile && preview.profile_table.is_none() {
        if let Some(result) = preview.result.as_ref() {
            preview.profile_table = Some(create_profile_table_state(result, window, cx));
        }
    }
    if preview.table_state.is_some() {
        return_focus_to_grid(preview, window, cx);
        return;
    }
    let Some(rows) = grid_rows(preview, read_only, cx) else {
        return;
    };
    let active_cell = preview.edit.selected_cell();
    let table = match &preview.grid {
        Some((table, _)) => {
            table.update(cx, |table, cx| {
                *table.delegate_mut() = rows;
                table.refresh(cx);
            });
            table.clone()
        }
        None => create_grid(preview, rows, window, cx),
    };
    let new_page = std::mem::take(&mut preview.grid_shows_old_page);
    let row_added = std::mem::take(&mut preview.edit.insert_staged);
    table.update(cx, |table, cx| {
        if new_page {
            table.scroll_to_row(0, cx);
        }
        if row_added {
            // New rows are drawn after the loaded ones.
            let rows = table.delegate().rows_count(cx);
            table.scroll_to_row(rows.saturating_sub(1), cx);
        }
        let shown = active_cell.and_then(|cell| table.delegate().display_cell(cell));
        match shown {
            Some((row, column)) if table.selected_cell() != shown => {
                table.set_selected_cell(row, column, cx);
                // Tab can open the editor on a cell that is still off screen.
                table.scroll_to_col(column, cx);
            }
            None if table.selected_cell().is_some() => table.clear_selection(cx),
            _ => {}
        }
    });
    preview.table_state = Some(table);
    return_focus_to_grid(preview, window, cx);
}

/// Keyboard shortcuts stop working when the focused control disappears, so the grid takes over.
fn return_focus_to_grid(preview: &mut TableDataPreview, window: &mut Window, cx: &mut App) {
    if preview.edit.has_open_draft() || !std::mem::take(&mut preview.edit.return_focus) {
        return;
    }
    if let Some((table, _)) = &preview.grid {
        table.focus_handle(cx).focus(window, cx);
    }
}

/// The grid entity lives as long as the tab, which keeps scrolling and focus when rows change.
fn create_grid(
    preview: &mut TableDataPreview,
    rows: TableDataRows,
    window: &mut Window,
    cx: &mut Context<QueryWorkbench>,
) -> Entity<TableState<TableDataRows>> {
    let table = cx.new(|cx| {
        TableState::new(rows, window, cx)
            .cell_selectable(true)
            .row_header(false)
            // Or the Kit turns a second click on a cell into a row selection.
            .row_selectable(false)
            .col_resizable(true)
    });
    let workbench = cx.weak_entity();
    let subscription = cx.subscribe_in(&table, window, move |this, table, event, window, cx| {
        if let (TableEvent::ColumnWidthsChanged(widths), Some(preview)) = (event, &mut this.table_preview) {
            table
                .read(cx)
                .delegate()
                .save_widths(widths, &mut preview.column_widths);
        }
        let click = RowClick::from_modifiers(window.modifiers(), cx);
        handle_preview_table_event(event, click, table, &workbench, cx);
    });
    preview.grid = Some((table.clone(), subscription));
    table
}

/// The loaded page with the staged changes laid over it.
fn grid_rows(preview: &TableDataPreview, read_only: bool, cx: &Context<QueryWorkbench>) -> Option<TableDataRows> {
    let mut result = preview.result.clone()?;
    let edit = &preview.edit;
    let info = preview.table_info.as_ref();
    let staged_cells = info.map_or_else(Default::default, |info| edit.staged_cell_coords(&result, info));
    let row_states = info.map_or_else(Vec::new, |info| {
        (0..result.rows.len())
            .map(|row| edit.row_state(&result, info, row))
            .collect()
    });
    let inserted_rows = edit.staged_insert_rows(&result.columns);
    if let Some(info) = info {
        edit.overlay(&mut result, info);
    }
    let editor = edit.editing_cell().map(|cell| InlineEditor {
        cell,
        text: edit.input_editor().cloned(),
        binary: edit.binary_editor().cloned(),
        hint: edit.editor_hint(),
        date_picker: edit.date_picker().cloned(),
        invalid: edit.error.is_some(),
    });
    let has_key = info.is_some_and(|info| info.primary_key.as_ref().is_some_and(|key| !key.is_empty()));
    let mut rows = TableDataRows::new(
        super::table_data_table::TableDataRowsParams {
            result,
            columns: preview.visible_columns(),
            sorts: preview.filter.sorts().to_vec(),
            workbench: cx.weak_entity(),
            staged_cells,
            row_states,
            inserted_rows,
            selection: preview.selection.clone(),
            editor,
            can_edit: !read_only && has_key && edit.accepts_changes(),
            can_check: has_key && !edit.has_open_draft(),
            offset: preview.offset,
            widths: preview.column_widths.clone(),
        },
        info,
    );
    rows.set_filter(&preview.quick_filter.read(cx).value());
    Some(rows)
}

/// The loaded cell a grid event is about; no column when the row itself was clicked.
fn event_target(event: &TableEvent, rows: &TableDataRows) -> Option<(usize, Option<usize>)> {
    let (row, column) = match event {
        TableEvent::SelectCell(row, column)
        | TableEvent::DoubleClickedCell(row, column)
        | TableEvent::RightClickedCell(row, column) => (*row, rows.data_column(*column)),
        TableEvent::SelectRow(row) | TableEvent::RightClickedRow(Some(row)) => (*row, None),
        _ => return None,
    };
    Some((rows.actual_row_index(row)?, column))
}

fn handle_preview_table_event(
    event: &TableEvent,
    click: RowClick,
    table: &Entity<TableState<TableDataRows>>,
    workbench: &gpui_kit::WeakEntity<QueryWorkbench>,
    cx: &mut App,
) {
    let Some((row, column)) = event_target(event, table.read(cx).delegate()) else {
        return;
    };
    let edits = matches!(event, TableEvent::DoubleClickedCell(..));
    let clicked = matches!(event, TableEvent::SelectCell(..) | TableEvent::SelectRow(_));
    let workbench = workbench.clone();
    cx.defer(move |cx| {
        let _ = workbench.update(cx, |workbench, cx| match column {
            Some(column) if edits => {
                workbench.begin_table_preview_cell_edit_at(row, column);
                cx.notify();
            }
            None if clicked => workbench.click_table_row(row, click, cx),
            _ => workbench.select_grid_target(row, column, cx),
        });
    });
}

/// Rows keep their loaded indices, but the copied rectangle follows the visible column order.
fn coordinate_bounds(coordinates: &[(usize, usize)], shown: &[usize]) -> Option<(usize, usize, usize, usize)> {
    let positions: std::collections::HashMap<_, _> = shown
        .iter()
        .copied()
        .enumerate()
        .map(|(position, column)| (column, position))
        .collect();
    let mut cells = coordinates
        .iter()
        .filter_map(|&(row, column)| Some((row, *positions.get(&column)?)));
    let (row, column) = cells.next()?;
    Some(cells.fold(
        (row, row, column, column),
        |(top, bottom, left, right), (row, column)| {
            (top.min(row), bottom.max(row), left.min(column), right.max(column))
        },
    ))
}

fn encode_preview_tsv(rows: &[Vec<String>]) -> String {
    let mut text = super::table_data_grid::encode_tsv(rows);
    // A bare final newline is a record terminator, not an empty last cell.
    if matches!(rows.last().map(Vec::as_slice), Some([cell]) if cell.is_empty()) {
        text.push_str("\"\"");
    }
    text
}

fn stage_preview_paste(
    edit: &mut TableDataEdit,
    result: &UiQueryResult,
    info: &UiTableInfo,
    rows: &[usize],
    columns: &[usize],
    values: &[Vec<String>],
) -> Result<(), String> {
    if values
        .iter()
        .flatten()
        .all(|value| parse_clipboard_field(value) == Some(value.as_str()))
    {
        return edit.stage_pasted_cells(result, info, rows, columns, values);
    }

    // The text-only batch cannot stage SQL NULL. Validate the entire mixed
    // paste against the same immutable rows before touching existing edits.
    let stage = |target: &mut TableDataEdit| {
        let bounds_error = "The pasted cells do not fit in the rows and columns shown here";
        for (i, fields) in values.iter().enumerate() {
            let &row = rows.get(i).ok_or(bounds_error)?;
            for (j, field) in fields.iter().enumerate() {
                let &column = columns.get(j).ok_or(bounds_error)?;
                match parse_clipboard_field(field) {
                    None => target.stage_null(result, info, row, column)?,
                    Some(raw) => target.stage_edit(result, info, row, column, raw)?,
                }
            }
        }
        Ok::<_, String>(())
    };
    for &row in rows.iter().take(values.len()) {
        if edit.row_state(result, info, row) == RowState::Deleted {
            return Err("This row is staged for deletion. Undo the deletion before editing it".to_owned());
        }
    }
    stage(&mut TableDataEdit::new())?;
    stage(edit)
}

pub(super) fn preview_cell_text(cell: &db_pro_protocol::UiCell) -> String {
    match cell {
        db_pro_protocol::UiCell::Null => "NULL".to_owned(),
        db_pro_protocol::UiCell::Boolean(value) => value.to_string(),
        db_pro_protocol::UiCell::Number(value)
        | db_pro_protocol::UiCell::Text(value)
        | db_pro_protocol::UiCell::Json(value)
        | db_pro_protocol::UiCell::Bytes(value) => value.clone(),
    }
}
