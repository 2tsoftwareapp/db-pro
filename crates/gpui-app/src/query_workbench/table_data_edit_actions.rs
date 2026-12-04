use db_pro_protocol::UiCommand;
use gpui_kit::App;

use super::QueryWorkbench;

mod insertion;

impl QueryWorkbench {
    pub(super) fn select_table_preview_cell(&mut self, row: usize, column: usize) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.select_cell(row, column);
        }
    }

    pub(super) fn begin_table_preview_cell_edit_at(&mut self, row: usize, column: usize) {
        if self.connection.readonly {
            return;
        }
        if let Some(preview) = &mut self.table_preview {
            if preview.request_id.is_some()
                || preview.edit.is_pending()
                || preview.edit.has_open_draft()
                || preview.edit.outcome_unknown
                || preview.edit.conflict_requires_discard
            {
                return;
            }
            preview.edit.begin_edit(row, column);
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
        if preview.request_id.is_some()
            || preview.edit.is_pending()
            || preview.edit.has_open_draft()
            || preview.edit.outcome_unknown
            || preview.edit.conflict_requires_discard
        {
            return;
        }
        if preview.table_info.is_none() {
            preview.edit.error = Some("Table structure is still loading".to_owned());
            return;
        }
        preview.edit.begin_edit(row, column);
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

    pub(super) fn stage_table_preview_cell_as_null(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some((row, column)) = preview.edit.editing_cell() else {
            return;
        };
        let (Some(result), Some(info)) = (preview.result.as_ref(), preview.table_info.as_ref()) else {
            preview.edit.error = Some("Table data or structure is still loading".to_owned());
            return;
        };
        match preview.edit.stage_null(result, info, row, column) {
            Ok(()) => preview.table_state = None,
            Err(error) => preview.edit.error = Some(error),
        }
    }

    pub(super) fn toggle_table_preview_selected_row_delete(&mut self) {
        if self.connection.readonly {
            return;
        }
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.request_id.is_some()
            || preview.edit.is_pending()
            || preview.edit.outcome_unknown
            || preview.edit.conflict_requires_discard
            || preview.edit.editing_cell().is_some()
            || preview.edit.insert_form().is_some()
            || preview.edit.delete_confirmation_open()
        {
            return;
        }
        let Some((row, _)) = preview.edit.selected_cell() else {
            return;
        };
        let (Some(result), Some(info)) = (preview.result.as_ref(), preview.table_info.as_ref()) else {
            preview.edit.error = Some("Table data or structure is still loading".to_owned());
            return;
        };
        if let Err(error) = preview.edit.toggle_row_delete(result, info, row) {
            preview.edit.error = Some(error);
        }
    }

    pub(super) fn discard_table_preview_edits(&mut self) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.clear();
            preview.table_state = None;
        }
    }

    pub(super) fn apply_table_preview_edits(&mut self) {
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

    pub(super) fn confirm_table_preview_edits(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if !preview.edit.delete_confirmation_open() {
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

fn preview_can_apply(preview: &super::table_data_preview::TableDataPreview) -> bool {
    preview.request_id.is_none()
        && !preview.edit.is_pending()
        && !preview.edit.outcome_unknown
        && !preview.edit.conflict_requires_discard
        && !preview.edit.delete_confirmation_open()
        && !preview.edit.has_open_draft()
        && preview.table_info.is_some()
        && preview.edit.staged_count() > 0
}
