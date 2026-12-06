use db_pro_protocol::{RequestId, UiCommand, UiEvent, UiQueryResult, UiTableDataSort, UiTableInfo};
use gpui_kit::component::{
    input::{InputEvent, InputState},
    table::TableState,
};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};

use super::cell_inspector_view::ValueInspectorState;
use super::export::{copy_cell_to_clipboard, copy_row_to_clipboard};
use super::table_data_profile_view::{create_profile_table_state, TableProfileTable};
use super::{table_data_filter::TableDataFilterState, table_data_table::TableDataRows, QueryWorkbench};
use crate::app::notifications::FeedbackLevel;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum TablePreviewMode {
    #[default]
    Data,
    Profile,
    Structure,
}

impl TablePreviewMode {
    pub(super) const ALL: [Self; 3] = [Self::Data, Self::Profile, Self::Structure];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Data => "Data",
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
    pub(super) mode: TablePreviewMode,
    pub(super) record_inspector_row: Option<usize>,
    pub(super) edit: super::table_data_edit::TableDataEdit,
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
            mode: TablePreviewMode::Data,
            record_inspector_row: None,
            edit: super::table_data_edit::TableDataEdit::new(),
            table_subscription: None,
        }
    }
}

impl QueryWorkbench {
    pub(super) fn open_table_preview(
        &mut self,
        schema: String,
        table: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(preview) = &mut self.table_preview {
            if preview.edit.staged_count() > 0 || preview.edit.has_open_draft() || preview.edit.is_pending() {
                preview.edit.error =
                    Some("Stage, save, or discard table changes before opening another table".to_owned());
                return;
            }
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
        self.table_preview = Some(preview);
        self.load_table_preview_info();
        self.load_table_preview_page();
    }

    pub(super) fn close_table_preview(&mut self) {
        if let Some(preview) = &mut self.table_preview {
            if preview.edit.staged_count() > 0 || preview.edit.has_open_draft() || preview.edit.is_pending() {
                preview.edit.error = Some("Stage, save, or discard table changes before leaving".to_owned());
                return;
            }
        }
        self.table_preview = None;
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
    }

    pub(super) fn set_table_preview_mode(&mut self, mode: TablePreviewMode) {
        if let Some(preview) = &mut self.table_preview {
            preview.mode = mode;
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
        preview.record_inspector_row = None;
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
        match self.bridge.send(command) {
            Ok(()) => preview.request_id = Some(request_id),
            Err(_) => {
                preview.request_id = None;
                preview.error = Some("Runtime command channel is closed".to_owned());
            }
        }
    }

    pub(super) fn on_table_preview_event(&mut self, event: &UiEvent) -> bool {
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
                    let last_page_offset = total_rows.saturating_sub(1) / preview.page_size * preview.page_size;
                    if *total_rows > 0 && preview.offset > last_page_offset {
                        preview.request_id = None;
                        preview.offset = last_page_offset;
                        preview.result = None;
                        preview.table_state = None;
                        preview.profile_table = None;
                        preview.table_subscription = None;
                        reload_clamped_page = true;
                    } else {
                        preview.request_id = None;
                        if *total_rows == 0 {
                            preview.offset = 0;
                        }
                        preview.result = Some(result.clone());
                        preview.profile_table = None;
                        preview.total_rows = *total_rows;
                        preview.error = None;
                        if preview.edit.outcome_unknown {
                            preview.edit.refreshed_after_unknown = true;
                            preview.edit.error = None;
                        }
                    }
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
    if let Some(info) = preview.table_info.as_ref() {
        preview.edit.overlay(&mut result, info);
    }
    let sort = preview.sort.clone();
    let quick_filter = preview.quick_filter.read(cx).value().to_string();
    let table_info = preview.table_info.clone();
    let table = cx.new(|cx| {
        let mut delegate = TableDataRows::new(result, sort, workbench.clone(), table_info.as_ref(), staged_cells);
        delegate.set_filter(&quick_filter);
        TableState::new(delegate, window, cx)
            .cell_selectable(true)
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
    let (display_row, column, is_double_click) = match event {
        gpui_kit::component::table::TableEvent::SelectCell(row, col) => (*row, *col, false),
        gpui_kit::component::table::TableEvent::DoubleClickedCell(row, col) => (*row, *col, true),
        _ => return,
    };
    let actual_row = table
        .read(cx)
        .delegate()
        .actual_row_index(display_row)
        .unwrap_or(display_row);
    let workbench = workbench.clone();
    cx.defer(move |cx| {
        if let Some(workbench) = workbench.upgrade() {
            workbench.update(cx, |workbench, cx| {
                if is_double_click {
                    workbench.begin_table_preview_cell_edit_at(actual_row, column);
                } else {
                    workbench.select_table_preview_cell(actual_row, column);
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
