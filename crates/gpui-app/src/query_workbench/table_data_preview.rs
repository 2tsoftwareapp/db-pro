use db_pro_protocol::{RequestId, UiCommand, UiEvent, UiQueryResult, UiTableDataSort, UiTableInfo};
use gpui_kit::component::{
    input::{InputEvent, InputState},
    table::TableState,
};
use gpui_kit::{App, AppContext as _, ClipboardItem, Context, Entity, Subscription, Window};

use super::cell_inspector_view::ValueInspectorState;
use super::export::{copy_cell_to_clipboard, copy_row_to_clipboard};
use super::results_view::row_matches_filter;
use super::table_data_grid::GridSelection;
use super::table_data_profile_view::{create_profile_table_state, TableProfileTable};
use super::{table_data_filter::TableDataFilterState, table_data_table::TableDataRows, QueryWorkbench};
use crate::app::notifications::FeedbackLevel;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum TablePreviewMode {
    #[default]
    Data,
    Record,
    Ddl,
    Profile,
    Structure,
}

impl TablePreviewMode {
    pub(super) const ALL: [Self; 5] = [Self::Data, Self::Record, Self::Ddl, Self::Profile, Self::Structure];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Data => "Grid",
            Self::Record => "Record",
            Self::Ddl => "DDL",
            Self::Profile => "Profile",
            Self::Structure => "Structure",
        }
    }
}

pub(super) struct TableDataPreview {
    pub(super) page_size: u64,
    pub(super) schema: String,
    pub(super) table: String,
    pub(super) request_id: Option<RequestId>,
    pub(super) result: Option<UiQueryResult>,
    pub(super) total_rows: u64,
    pub(super) offset: u64,
    pub(super) error: Option<String>,
    pub(super) table_state: Option<Entity<TableState<TableDataRows>>>,
    pub(super) profile_table: Option<Entity<TableState<TableProfileTable>>>,
    pub(super) quick_filter: Entity<InputState>,
    pub(super) _quick_filter_sub: Subscription,
    pub(super) filter: TableDataFilterState,
    pub(super) sort: Option<UiTableDataSort>,
    pub(super) table_info_request: Option<RequestId>,
    pub(super) table_info: Option<UiTableInfo>,
    pub(super) table_info_error: Option<String>,
    pub(super) ddl_request: Option<RequestId>,
    pub(super) ddl_sql: Option<String>,
    pub(super) ddl_error: Option<String>,
    pub(super) mode: TablePreviewMode,
    pub(super) record_inspector_row: Option<usize>,
    pub(super) record_view_row: usize,
    pub(super) edit: super::table_data_edit::TableDataEdit,
    pub(super) selection: GridSelection,
    pub(super) table_subscription: Option<Subscription>,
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
            result: None,
            total_rows: 0,
            offset: 0,
            error: None,
            table_state: None,
            profile_table: None,
            quick_filter,
            _quick_filter_sub: quick_filter_sub,
            filter,
            sort: None,
            table_info_request: None,
            table_info: None,
            table_info_error: None,
            ddl_request: None,
            ddl_sql: None,
            ddl_error: None,
            mode: TablePreviewMode::Data,
            record_inspector_row: None,
            record_view_row: 0,
            edit: super::table_data_edit::TableDataEdit::new(),
            selection: GridSelection::default(),
            table_subscription: None,
        }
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
        let key = (schema.clone(), table.clone());
        if self.active_table_key().as_ref() == Some(&key) {
            return;
        }
        if self.table_tab_order.contains(&key) {
            self.activate_table_tab(&key);
            return;
        }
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
        if !self.park_table_preview("Stage, save, or discard table changes before opening another table") {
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
        let filter = TableDataFilterState::new(&columns, window, cx);
        let mut preview = TableDataPreview::new(schema, table, filter, window, cx);
        preview.page_size = crate::app::preferences::page_size(cx);
        let key = (preview.schema.clone(), preview.table.clone());
        self.table_tab_order.push(key);
        self.table_preview = Some(preview);
        self.load_table_preview_info();
        self.load_table_preview_page();
    }

    /// Leaves the table view for the query tab underneath; the table stays open as a tab.
    pub(super) fn close_table_preview(&mut self) {
        self.park_table_preview("Stage, save, or discard table changes before leaving");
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
            .is_some_and(|preview| preview.edit.is_pending())
        {
            return;
        }
        self.load_table_preview_info();
        self.load_table_preview_page();
        if self
            .table_preview
            .as_ref()
            .is_some_and(|p| p.mode == TablePreviewMode::Ddl || p.ddl_sql.is_some())
        {
            self.load_active_table_preview_ddl();
        }
    }

    pub(super) fn load_active_table_preview_ddl(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.ddl_request.is_some() {
            return;
        }
        preview.ddl_error = None;
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::LoadTableDdl {
            request_id,
            connection_id: self.connection.id.clone(),
            schema: preview.schema.clone(),
            table: preview.table.clone(),
        };
        match self.bridge.send(command) {
            Ok(()) => preview.ddl_request = Some(request_id),
            Err(_) => preview.ddl_error = Some("Runtime command channel is closed".to_owned()),
        }
    }

    pub(super) fn set_table_preview_mode(&mut self, mode: TablePreviewMode) {
        let should_load_ddl = if let Some(preview) = &mut self.table_preview {
            if mode == TablePreviewMode::Record {
                preview.record_view_row = preview.edit.selected_cell().map_or(0, |(row, _)| row);
            }
            preview.mode = mode;
            mode == TablePreviewMode::Ddl && preview.ddl_sql.is_none() && preview.ddl_request.is_none()
        } else {
            false
        };
        if should_load_ddl {
            self.load_active_table_preview_ddl();
        }
    }

    pub(super) fn sync_table_preview_quick_filter(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let query = preview.quick_filter.read(cx).value().to_string();
        if let Some(table) = preview.table_state.clone() {
            table.update(cx, |table, cx| {
                table.delegate_mut().set_filter(&query);
                table.refresh(cx);
            });
        }
        preview.edit.reset_selection();
        preview.selection.clear();
        preview.record_inspector_row = None;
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

    pub(super) fn copy_selected_preview_cell(&mut self, cx: &mut Context<Self>) {
        let Some((row, col)) = self.table_preview.as_ref().and_then(|p| p.edit.selected_cell()) else {
            return;
        };
        let Some((_, cell)) = self.selected_preview_cell_data(row, col, cx) else {
            return;
        };
        copy_cell_to_clipboard(&cell, cx);
        self.push_toast(FeedbackLevel::Info, "Copied", "Copied cell value to clipboard.");
        cx.notify();
    }

    pub(super) fn copy_selected_preview_row(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = self.table_preview.as_ref() else {
            return;
        };
        let Some((row, _)) = preview.edit.selected_cell() else {
            return;
        };
        let copied = if let Some(table) = &preview.table_state {
            let result = table.read(cx).delegate().result();
            result.rows.get(row).map(|cells| (result.columns.len(), cells.clone()))
        } else {
            preview
                .result
                .as_ref()
                .and_then(|result| result.rows.get(row).map(|cells| (result.columns.len(), cells.clone())))
        };
        let Some((col_count, cells)) = copied else {
            return;
        };
        copy_row_to_clipboard(col_count, &cells, cx);
        self.push_toast(FeedbackLevel::Info, "Copied", "Copied row as TSV to clipboard.");
        cx.notify();
    }

    pub(super) fn copy_table_preview_selection(&self, include_headers: bool, cx: &mut App) {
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
        let Some((min_row, max_row, min_column, max_column)) = coordinate_bounds(&coordinates) else {
            return;
        };
        let visible_rows = visible_preview_rows(preview, cx)
            .into_iter()
            .collect::<std::collections::HashSet<_>>();
        let mut rows = Vec::new();
        if include_headers {
            rows.push(
                (min_column..=max_column)
                    .map(|column| result.columns[column].name.clone())
                    .collect::<Vec<_>>(),
            );
        }
        for row_index in min_row..=max_row {
            if !visible_rows.contains(&row_index) {
                continue;
            }
            rows.push(
                (min_column..=max_column)
                    .map(|column_index| {
                        if !preview.selection.is_empty() && !preview.selection.contains(row_index, column_index) {
                            String::new()
                        } else {
                            result
                                .rows
                                .get(row_index)
                                .and_then(|row| row.get(column_index))
                                .map_or_else(String::new, preview_cell_text)
                        }
                    })
                    .collect(),
            );
        }
        cx.write_to_clipboard(ClipboardItem::new_string(super::table_data_grid::encode_tsv(&rows)));
    }

    pub(super) fn paste_table_preview_cells(&mut self, text: &str) {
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
        let (Some(result), Some(info)) = (preview.result.as_ref(), preview.table_info.as_ref()) else {
            preview.edit.error = Some("Table data or structure is still loading".to_owned());
            return;
        };
        match preview.edit.stage_pasted_cells(result, info, row, column, &values) {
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

    pub(super) fn sort_table_preview(&mut self, sort: Option<UiTableDataSort>) {
        if self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.edit.is_pending())
        {
            return;
        }
        if let Some(preview) = &mut self.table_preview {
            preview.sort = sort;
            preview.offset = 0;
        }
        self.load_table_preview_page();
    }

    pub(super) fn previous_table_preview_page(&mut self) {
        if self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.edit.is_pending())
        {
            return;
        }
        if let Some(preview) = &mut self.table_preview {
            preview.offset = preview.offset.saturating_sub(preview.page_size);
        }
        self.load_table_preview_page();
    }

    pub(super) fn next_table_preview_page(&mut self) {
        if self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.edit.is_pending())
        {
            return;
        }
        if let Some(preview) = &mut self.table_preview {
            if preview.offset.saturating_add(preview.page_size) < preview.total_rows {
                preview.offset = preview.offset.saturating_add(preview.page_size);
            }
        }
        self.load_table_preview_page();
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
        let command = UiCommand::LoadTableData {
            request_id,
            connection_id: self.connection.id.clone(),
            schema: preview.schema.clone(),
            table: preview.table.clone(),
            limit: preview.page_size,
            offset: preview.offset,
            filters: preview.filter.applied().to_vec(),
            sorts: preview.sort.clone().into_iter().collect(),
        };
        preview.error = None;
        preview.result = None;
        preview.table_state = None;
        preview.profile_table = None;
        preview.table_subscription = None;
        preview.record_inspector_row = None;
        preview.edit.reset_selection();
        preview.selection.clear();
        match self.bridge.send(command) {
            Ok(()) => preview.request_id = Some(request_id),
            Err(_) => {
                preview.request_id = None;
                preview.error = Some("Runtime command channel is closed".to_owned());
            }
        }
    }

    pub(super) fn on_active_table_preview_event(&mut self, event: &UiEvent) -> bool {
        if self.handle_table_changes_applied(event) || self.handle_table_changes_failed(event) {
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
                    preview.table_info_error = None;
                    if preview.result.is_some() {
                        preview.table_state = None;
                        preview.table_subscription = None;
                    }
                    true
                }
                UiEvent::TableDataLoaded {
                    request_id,
                    result,
                    total_rows,
                } if preview.request_id == Some(*request_id) => {
                    reload_clamped_page = apply_table_data_loaded(preview, result, *total_rows);
                    true
                }
                _ if apply_table_ddl_event(
                    &mut preview.ddl_request,
                    &mut preview.ddl_sql,
                    &mut preview.ddl_error,
                    event,
                ) =>
                {
                    true
                }
                UiEvent::QueryFailed { request_id, message } if preview.table_info_request == Some(*request_id) => {
                    preview.table_info_request = None;
                    preview.table_info_error = Some(message.clone());
                    true
                }
                UiEvent::QueryFailed { request_id, message } if preview.request_id == Some(*request_id) => {
                    preview.request_id = None;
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
        preview.edit.clear();
        preview.table_state = None;
        preview.profile_table = None;
        preview.table_subscription = None;
        self.load_table_preview_page();
        true
    }

    fn handle_table_changes_failed(&mut self, event: &UiEvent) -> bool {
        let UiEvent::TableChangesFailed {
            request_id,
            code,
            message,
            rolled_back,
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
        preview.edit.refreshed_after_unknown = false;
        preview.edit.conflict_requires_discard = *rolled_back && code == "CONFLICT";
        preview.edit.error = Some(if preview.edit.conflict_requires_discard {
            "This row changed or was deleted since it was loaded. Discard staged edits, then reload live rows before editing again."
                .to_owned()
        } else if *rolled_back {
            message.clone()
        } else {
            format!("{message}. Reload the live rows before discarding these staged changes.")
        });
        preview.table_state = None;
        preview.profile_table = None;
        preview.table_subscription = None;
        if !rolled_back {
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
        preview.table_subscription = None;
        return true;
    }
    if total_rows == 0 {
        preview.offset = 0;
    }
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

pub(super) fn apply_table_ddl_event(
    ddl_request: &mut Option<RequestId>,
    ddl_sql: &mut Option<String>,
    ddl_error: &mut Option<String>,
    event: &UiEvent,
) -> bool {
    match event {
        UiEvent::TableDdlLoaded { request_id, sql } if *ddl_request == Some(*request_id) => {
            *ddl_request = None;
            *ddl_sql = Some(sql.clone());
            *ddl_error = None;
            true
        }
        UiEvent::QueryFailed { request_id, message } if *ddl_request == Some(*request_id) => {
            *ddl_request = None;
            *ddl_error = Some(message.clone());
            true
        }
        _ => false,
    }
}

pub(super) fn ensure_table_state(
    preview: &mut TableDataPreview,
    window: &mut Window,
    cx: &mut Context<QueryWorkbench>,
    workbench: gpui_kit::WeakEntity<QueryWorkbench>,
) {
    if preview.mode == TablePreviewMode::Profile && preview.profile_table.is_none() {
        if let Some(result) = preview.result.as_ref() {
            preview.profile_table = Some(create_profile_table_state(result, window, cx));
        }
    }
    if preview.table_state.is_some() {
        return;
    }
    let Some(mut result) = preview.result.clone() else {
        return;
    };
    let staged_cells = preview
        .table_info
        .as_ref()
        .map(|info| preview.edit.staged_cell_coords(&result, info))
        .unwrap_or_default();
    let deleted_rows = preview
        .table_info
        .as_ref()
        .map(|info| {
            (0..result.rows.len())
                .filter(|row| preview.edit.is_row_delete_staged(&result, info, *row))
                .collect()
        })
        .unwrap_or_default();
    let inserted_rows = preview.edit.staged_insert_rows(&result.columns);
    if let Some(info) = preview.table_info.as_ref() {
        preview.edit.overlay(&mut result, info);
    }
    let sort = preview.sort.clone();
    let quick_filter = preview.quick_filter.read(cx).value().to_string();
    let table_info = preview.table_info.clone();
    let table = cx.new(|cx| {
        let selection = preview.selection.clone();
        let mut delegate = TableDataRows::new(super::table_data_table::TableDataRowsParams {
            result,
            sort,
            workbench: workbench.clone(),
            table_info: table_info.as_ref(),
            staged_cells,
            deleted_rows,
            inserted_rows,
            selection,
            editing_cell: preview.edit.editing_cell(),
            editor: preview.edit.input_editor().cloned(),
            binary_editor: preview.edit.binary_editor().cloned(),
            editor_hint: preview.edit.editor_hint(),
            date_picker: preview.edit.date_picker().cloned(),
            editing_invalid: preview.edit.error.is_some(),
        });
        delegate.set_filter(&quick_filter);
        TableState::new(delegate, window, cx)
            .cell_selectable(true)
            .row_header(false)
            .col_resizable(true)
    });
    let table_for_events = table.clone();
    preview.table_subscription = Some(cx.subscribe(&table, move |_, _, event, cx| {
        handle_preview_table_event(event, &table_for_events, &workbench, cx);
    }));
    preview.table_state = Some(table);
}

fn handle_preview_table_event(
    event: &gpui_kit::component::table::TableEvent,
    table: &Entity<TableState<TableDataRows>>,
    workbench: &gpui_kit::WeakEntity<QueryWorkbench>,
    cx: &mut App,
) {
    let context_target = match event {
        gpui_kit::component::table::TableEvent::RightClickedCell(row, column) => Some((*row, Some(*column))),
        gpui_kit::component::table::TableEvent::RightClickedRow(Some(row)) => Some((*row, None)),
        _ => None,
    };
    if let Some((display_row, display_column)) = context_target {
        let actual_row = table.read(cx).delegate().actual_row_index(display_row);
        if let Some(actual_row) = actual_row {
            table.update(cx, |table, cx| table.set_right_clicked_row(Some(display_row), cx));
            let workbench = workbench.clone();
            cx.defer(move |cx| {
                if let Some(workbench) = workbench.upgrade() {
                    workbench.update(cx, |workbench, cx| {
                        if let Some(data_column) = display_column.and_then(|column| column.checked_sub(1)) {
                            workbench.select_table_preview_cell(actual_row, data_column, cx);
                        } else {
                            workbench.select_table_preview_row(actual_row, cx);
                        }
                    });
                }
            });
        }
        return;
    }
    let (display_row, display_column, is_double_click) = match event {
        gpui_kit::component::table::TableEvent::SelectCell(row, col) => (*row, *col, false),
        gpui_kit::component::table::TableEvent::DoubleClickedCell(row, col) => (*row, *col, true),
        gpui_kit::component::table::TableEvent::SelectRow(row) => (*row, 0, false),
        _ => return,
    };
    let (actual_row, column) = {
        let table = table.read(cx);
        let delegate = table.delegate();
        let Some(actual_row) = delegate.actual_row_index(display_row) else {
            return;
        };
        if display_column == 0 {
            (actual_row, None)
        } else {
            (actual_row, Some(display_column - 1))
        }
    };
    let workbench = workbench.clone();
    cx.defer(move |cx| {
        if let Some(workbench) = workbench.upgrade() {
            workbench.update(cx, |workbench, cx| {
                if is_double_click {
                    if let Some(column) = column {
                        workbench.begin_table_preview_cell_edit_at(actual_row, column);
                    }
                } else {
                    if let Some(column) = column {
                        workbench.select_table_preview_cell(actual_row, column, cx);
                    } else {
                        workbench.select_table_preview_row(actual_row, cx);
                    }
                    if let Some(preview) = &mut workbench.table_preview {
                        if preview.record_inspector_row.is_some() {
                            preview.record_inspector_row = Some(actual_row);
                        }
                    }
                }
                cx.notify();
            });
        }
    });
}

fn coordinate_bounds(coordinates: &[(usize, usize)]) -> Option<(usize, usize, usize, usize)> {
    let first = *coordinates.first()?;
    Some(coordinates.iter().fold(
        (first.0, first.0, first.1, first.1),
        |(min_row, max_row, min_column, max_column), (row, column)| {
            (
                min_row.min(*row),
                max_row.max(*row),
                min_column.min(*column),
                max_column.max(*column),
            )
        },
    ))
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
