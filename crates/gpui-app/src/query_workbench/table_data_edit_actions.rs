use db_pro_protocol::UiCommand;
use gpui_kit::{App, Context};

use super::row_selection::RowClick;
use super::table_data_preview::TableDataPreview;
use super::QueryWorkbench;

impl QueryWorkbench {
    pub(super) fn duplicate_selected_table_preview_row(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some((row, _)) = preview.edit.selected_cell() else {
            return;
        };
        let (Some(result), Some(info)) = (preview.result.clone(), preview.table_info.clone()) else {
            return;
        };
        if let Err(error) = preview.edit.open_duplicate_form(row, &result, &info, window, cx) {
            preview.edit.error = Some(error);
        }
    }

    /// Selects what was clicked: one cell, or the whole row from its number.
    /// A click on a row number; with Shift or Ctrl/Cmd it adds to the rows picked before.
    pub(super) fn click_table_row(&mut self, row: usize, click: RowClick, cx: &mut Context<Self>) {
        let extends = |preview: &TableDataPreview| match click {
            RowClick::Replace => false,
            // The first modified click starts a selection of rows, not of the focused cell.
            RowClick::Extend => true,
            RowClick::Toggle => !preview.selection.rows().is_empty(),
        };
        match &mut self.table_preview {
            Some(preview) if extends(preview) => {
                let columns = preview.result.as_ref().map_or(0, |result| result.columns.len());
                let extend = click == RowClick::Extend;
                preview.selection.select_row(row, columns, extend, !extend);
                self.show_table_selection(cx);
            }
            _ => self.select_table_preview_row(row, cx),
        }
        cx.notify();
    }

    fn show_table_selection(&self, cx: &mut Context<Self>) {
        let Some(preview) = &self.table_preview else {
            return;
        };
        if let Some(table) = preview.table_state.clone() {
            let selection = preview.selection.clone();
            table.update(cx, |table, cx| {
                table.delegate_mut().set_selection(selection);
                cx.notify();
            });
        }
    }

    pub(super) fn select_grid_target(&mut self, row: usize, column: Option<usize>, cx: &mut Context<Self>) {
        match column {
            Some(column) if self.is_active_table_cell(row, column) => {}
            Some(column) => self.select_table_preview_cell(row, column, cx),
            None => self.select_table_preview_row(row, cx),
        }
        cx.notify();
    }

    fn is_active_table_cell(&self, row: usize, column: usize) -> bool {
        self.table_preview.as_ref().is_some_and(|preview| {
            preview.edit.selected_cell() == Some((row, column)) && preview.selection.contains(row, column)
        })
    }

    pub(super) fn select_table_preview_cell(&mut self, row: usize, column: usize, cx: &mut Context<Self>) {
        let table = if let Some(preview) = &mut self.table_preview {
            preview.edit.select_cell(row, column);
            preview.selection.select_cell(row, column, false, false);
            preview.record_view_row = row;
            preview
                .table_state
                .clone()
                .map(|table| (table, preview.selection.clone()))
        } else {
            None
        };
        if let Some((table, selection)) = table {
            table.update(cx, |table, cx| {
                table.delegate_mut().set_selection(selection);
                cx.notify();
            });
        }
    }

    pub(super) fn select_table_preview_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let table = if let Some(preview) = &mut self.table_preview {
            let columns = preview.result.as_ref().map_or(0, |result| result.columns.len());
            let first_column = preview.visible_columns().first().copied().unwrap_or(0);
            preview.selection.select_row(row, columns, false, false);
            preview.record_view_row = row;
            if columns > 0 {
                preview.edit.select_cell(row, first_column);
            }
            preview
                .table_state
                .clone()
                .map(|table| (table, preview.selection.clone()))
        } else {
            None
        };
        if let Some((table, selection)) = table {
            table.update(cx, |table, cx| {
                table.delegate_mut().set_selection(selection);
                cx.notify();
            });
        }
    }

    pub(super) fn begin_table_preview_cell_edit_at(&mut self, row: usize, column: usize) {
        if self.connection.readonly {
            return;
        }
        if let Some(preview) = &mut self.table_preview {
            if preview.request_id.is_some() || !preview.edit.accepts_changes() || preview.edit.has_open_draft() {
                return;
            }
            preview.edit.begin_edit(row, column);
            preview.table_state = None;
        }
    }

    pub(super) fn begin_table_preview_cell_edit(&mut self) {
        if self.connection.readonly {
            return;
        }
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some((row, column)) = preview.edit.selected_cell() else {
            return;
        };
        if preview.request_id.is_some() || !preview.edit.accepts_changes() || preview.edit.has_open_draft() {
            return;
        }
        if preview.table_info.is_none() {
            preview.edit.error = Some("Table structure is still loading".to_owned());
            return;
        }
        preview.edit.begin_edit(row, column);
        preview.table_state = None;
    }

    pub(super) fn stage_table_preview_cell_edit(&mut self, cx: &App) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if self.connection.readonly {
            preview.edit.error = Some("Connect with write access to edit rows".to_owned());
            return;
        }
        let Some((row, column)) = preview.edit.editing_cell() else {
            return;
        };
        let Some(raw) = preview.edit.editor_value(cx) else {
            return;
        };
        let Some(result) = preview.result.as_ref() else {
            return;
        };
        let Some(info) = preview.table_info.as_ref() else {
            preview.edit.error = Some("Table structure is still loading".to_owned());
            return;
        };
        match preview.edit.stage_edit(result, info, row, column, &raw) {
            Ok(()) => preview.table_state = None,
            Err(error) => preview.edit.error = Some(error),
        }
    }

    /// Marks the focused row for deletion, or takes that back.
    pub(super) fn toggle_focused_row_delete(&mut self) {
        let focused = self
            .table_preview
            .as_ref()
            .and_then(|preview| preview.edit.selected_cell());
        if let Some((row, _)) = focused {
            self.toggle_rows_delete(&[row]);
        }
    }

    /// The same for every row a bulk action is about.
    pub(super) fn toggle_target_rows_delete(&mut self) {
        let rows = self
            .table_preview
            .as_ref()
            .map_or_else(Vec::new, |preview| preview.selection.target_rows());
        self.toggle_rows_delete(&rows);
    }

    fn toggle_rows_delete(&mut self, rows: &[usize]) {
        if self.connection.readonly || rows.is_empty() {
            return;
        }
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.request_id.is_some()
            || !preview.edit.accepts_changes()
            || preview.edit.has_open_draft()
            || preview.edit.delete_confirmation_open()
        {
            return;
        }
        let (Some(result), Some(info)) = (preview.result.as_ref(), preview.table_info.as_ref()) else {
            preview.edit.error = Some("Table data or structure is still loading".to_owned());
            return;
        };
        match preview.edit.toggle_rows_delete(result, info, rows) {
            Ok(()) => preview.table_state = None,
            Err(error) => preview.edit.error = Some(error),
        }
    }

    pub(super) fn discard_table_preview_edits(&mut self) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.clear();
            preview.table_state = None;
        }
    }

    /// Sends the reviewed changes, after one more question when rows would be deleted.
    pub(super) fn submit_table_preview_edits(&mut self) {
        if self.connection.readonly {
            return;
        }
        if self.has_open_query_work() {
            self.show_open_query_work_error();
            return;
        }
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if !preview_can_apply(preview) {
            return;
        }
        if preview.edit.staged_delete_count() > 0 {
            preview.edit.open_delete_confirmation();
            return;
        }
        self.dispatch_table_preview_edits();
    }

    pub(super) fn confirm_table_preview_edits(&mut self, cx: &App) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if !preview.edit.delete_confirmation_open() || !preview.edit.delete_is_confirmed(cx) {
            return;
        }
        preview.edit.close_delete_confirmation();
        self.dispatch_table_preview_edits();
    }

    pub(super) fn cancel_table_preview_delete_confirmation(&mut self) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.close_delete_confirmation();
        }
    }

    fn dispatch_table_preview_edits(&mut self) {
        if self.connection.readonly {
            return;
        }
        if self.has_open_query_work() {
            self.show_open_query_work_error();
            return;
        }
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if !preview_can_apply(preview) {
            return;
        }
        let changes = preview.edit.mutations();
        if changes.is_empty() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::ApplyTableChanges {
            request_id,
            connection_id: self.connection.id.clone(),
            schema: preview.schema.clone(),
            table: preview.table.clone(),
            changes,
        };
        match self.bridge.send(command) {
            Ok(()) => {
                preview.edit.apply_request = Some(request_id);
                preview.edit.error = None;
            }
            Err(_) => preview.edit.error = Some("Runtime command channel is closed".to_owned()),
        }
    }

    fn has_open_query_work(&self) -> bool {
        self.tabs
            .iter()
            .any(|tab| tab.running_request.is_some() || tab.in_transaction || tab.pending_transaction.is_some())
    }

    fn show_open_query_work_error(&mut self) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.error = Some("Finish running queries and close transactions before applying edits".to_owned());
        }
    }
}

pub(super) fn preview_can_apply(preview: &super::table_data_preview::TableDataPreview) -> bool {
    preview.request_id.is_none()
        && preview.edit.accepts_changes()
        && !preview.edit.delete_confirmation_open()
        && !preview.edit.has_open_draft()
        && preview.table_info.is_some()
        && preview.edit.staged_count() > 0
}
