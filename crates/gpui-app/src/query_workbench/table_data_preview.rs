use db_pro_protocol::{RequestId, UiCommand, UiEvent, UiQueryResult, UiTableDataSort, UiTableInfo};
use gpui_kit::component::table::TableState;
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};

use super::{QueryWorkbench, table_data_filter::TableDataFilterState, table_data_table::TableDataRows};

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
    pub(super) filter: TableDataFilterState,
    pub(super) sort: Option<UiTableDataSort>,
    pub(super) table_info_request: Option<RequestId>,
    pub(super) table_info: Option<UiTableInfo>,
    pub(super) table_info_error: Option<String>,
    pub(super) show_structure: bool,
    pub(super) edit: super::table_data_edit::TableDataEdit,
    pub(super) table_subscription: Option<Subscription>,
}

impl TableDataPreview {
    fn new(schema: String, table: String, filter: TableDataFilterState) -> Self {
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
            filter,
            sort: None,
            table_info_request: None,
            table_info: None,
            table_info_error: None,
            show_structure: false,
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
        let mut preview = TableDataPreview::new(schema, table, filter);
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

    pub(super) fn toggle_table_structure(&mut self) {
        if let Some(preview) = &mut self.table_preview {
            preview.show_structure = !preview.show_structure;
        }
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
            filters: preview.filter.applied().cloned().into_iter().collect(),
            sorts: preview.sort.clone().into_iter().collect(),
        };
        preview.error = None;
        preview.result = None;
        preview.table_state = None;
        preview.table_subscription = None;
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
                        preview.table_subscription = None;
                        reload_clamped_page = true;
                    } else {
                        preview.request_id = None;
                        if *total_rows == 0 {
                            preview.offset = 0;
                        }
                        preview.result = Some(result.clone());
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
    if preview.table_state.is_some() {
        return;
    }
    let Some(mut result) = preview.result.clone() else {
        return;
    };
    if let Some(info) = preview.table_info.as_ref() {
        preview.edit.overlay(&mut result, info);
    }
    let sort = preview.sort.clone();
    let table = cx.new(|cx| {
        TableState::new(TableDataRows::new(result, sort, workbench.clone()), window, cx).cell_selectable(true)
    });
    preview.table_subscription = Some(cx.subscribe(&table, move |_, _, event, cx| match event {
        gpui_kit::component::table::TableEvent::SelectCell(row, column) => {
            let workbench = workbench.clone();
            let (row, column) = (*row, *column);
            cx.defer(move |cx| {
                if let Some(workbench) = workbench.upgrade() {
                    workbench.update(cx, |workbench, cx| {
                        workbench.select_table_preview_cell(row, column);
                        cx.notify();
                    });
                }
            });
        }
        gpui_kit::component::table::TableEvent::DoubleClickedCell(row, column) => {
            let workbench = workbench.clone();
            let (row, column) = (*row, *column);
            cx.defer(move |cx| {
                if let Some(workbench) = workbench.upgrade() {
                    workbench.update(cx, |workbench, cx| {
                        workbench.begin_table_preview_cell_edit_at(row, column);
                        cx.notify();
                    });
                }
            });
        }
        _ => {}
    }));
    preview.table_state = Some(table);
}
