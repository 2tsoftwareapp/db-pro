//! Reviewing staged changes, sending them, and settling the ones the database refused.

use db_pro_protocol::{UiCommand, UiEvent};

use super::table_data_edit::conflict::LiveRow;
use super::table_data_edit::review::StagedRef;
use super::table_data_edit::StagedSqlPreview;
use super::QueryWorkbench;

pub(super) const CHANNEL_CLOSED: &str = "Runtime command channel is closed";
const FINISH_EDIT: &str = "Stage or cancel the open edit before submitting.";

/// A value picked in the inspector or the menu, without opening the cell editor.
pub(super) enum PickedValue {
    Text(String),
    Null,
}

impl QueryWorkbench {
    /// Save shows what would be sent; Save again, or Submit, sends it.
    pub(super) fn save_table_preview_edits(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.edit.has_open_draft() {
            preview.edit.error = Some(FINISH_EDIT.to_owned());
            return;
        }
        if preview.edit.staged_count() == 0 {
            return;
        }
        if preview.edit.review_open {
            self.submit_table_preview_edits();
        } else {
            preview.edit.review_open = true;
        }
    }

    pub(super) fn close_table_review(&mut self) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.review_open = false;
            preview.edit.return_focus = true;
            preview.edit.close_delete_confirmation();
        }
    }

    /// Asks for the statements again when the staged changes are not the ones shown.
    pub(super) fn sync_staged_sql_preview(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if !preview.edit.review_open || preview.edit.conflict().is_some() || preview.edit.is_pending() {
            return;
        }
        let changes = preview.edit.mutations();
        let known = preview.edit.sql_preview.as_ref();
        if changes.is_empty() || known.is_some_and(|known| known.changes == changes) {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let sent = self.bridge.send(UiCommand::PreviewTableChanges {
            request_id,
            connection_id: self.connection.id.clone(),
            schema: preview.schema.clone(),
            table: preview.table.clone(),
            changes: changes.clone(),
        });
        preview.edit.sql_preview = Some(StagedSqlPreview {
            changes,
            request: sent.is_ok().then_some(request_id),
            statements: sent.map(|()| Vec::new()).map_err(|_| CHANNEL_CLOSED.to_owned()),
        });
    }

    pub(super) fn handle_staged_sql_event(&mut self, event: &UiEvent) -> bool {
        let Some(shown) = self
            .table_preview
            .as_mut()
            .and_then(|preview| preview.edit.sql_preview.as_mut())
        else {
            return false;
        };
        match event {
            UiEvent::TableChangesPreviewed { request_id, statements } if shown.request == Some(*request_id) => {
                shown.statements = Ok(statements.clone());
            }
            UiEvent::QueryFailed { request_id, message } if shown.request == Some(*request_id) => {
                shown.statements = Err(message.clone());
            }
            _ => return false,
        }
        shown.request = None;
        true
    }

    /// Reads the row behind a conflict again, to compare it with the staged values.
    pub(super) fn load_conflicting_row(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let (schema, table) = (preview.schema.clone(), preview.table.clone());
        let Some(conflict) = preview.edit.conflict_mut() else {
            return;
        };
        let condition = match conflict.row_condition() {
            Ok(condition) => condition,
            Err(error) => {
                conflict.live = LiveRow::Failed(error);
                return;
            }
        };
        let request_id = self.bridge.next_request_id();
        let sent = self.bridge.send(UiCommand::LoadTableData {
            request_id,
            connection_id: self.connection.id.clone(),
            schema,
            table,
            limit: 1,
            offset: 0,
            condition: Some(condition),
            sorts: Vec::new(),
            known_total: None,
        });
        conflict.live = match sent {
            Ok(()) => LiveRow::Loading(request_id),
            Err(_) => LiveRow::Failed(CHANNEL_CLOSED.to_owned()),
        };
    }

    pub(super) fn handle_conflicting_row_event(&mut self, event: &UiEvent) -> bool {
        let Some(preview) = &mut self.table_preview else {
            return false;
        };
        let Some(conflict) = preview.edit.conflict_mut() else {
            return false;
        };
        let expected = conflict.request();
        match event {
            UiEvent::TableDataLoaded { request_id, result, .. } if expected == Some(*request_id) => {
                conflict.receive(result);
            }
            UiEvent::QueryFailed { request_id, message } if expected == Some(*request_id) => {
                conflict.live = LiveRow::Failed(message.clone());
            }
            _ => return false,
        }
        if let (Some(result), Some(info)) = (&mut preview.result, &preview.table_info) {
            preview.edit.show_live_row(result, info);
        }
        preview.table_state = None;
        true
    }

    /// Drops the refused values and shows the ones in the database.
    pub(super) fn keep_conflicting_database_values(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let row_is_gone = matches!(
            preview.edit.conflict().map(|conflict| &conflict.live),
            Some(LiveRow::Missing)
        );
        preview.edit.keep_database_values();
        preview.table_state = None;
        if row_is_gone {
            preview.cached_total = None;
            self.load_table_preview_page();
        }
    }

    pub(super) fn restage_conflicting_values(&mut self) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.restage_conflict();
            preview.table_state = None;
        }
    }

    pub(super) fn revert_staged_change(&mut self, target: StagedRef) {
        if let Some(preview) = &mut self.table_preview {
            if preview.edit.accepts_changes() {
                preview.edit.revert(target);
                preview.table_state = None;
            }
        }
    }

    pub(super) fn revert_selected_table_row(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some((row, _)) = preview.edit.selected_cell() else {
            return;
        };
        if !preview.edit.accepts_changes() {
            return;
        }
        if let (Some(result), Some(info)) = (&preview.result, &preview.table_info) {
            preview.edit.revert_row(result, info, row);
            preview.table_state = None;
        }
    }

    /// Stages a value for the focused cell.
    pub(super) fn stage_picked_value(&mut self, value: &PickedValue) {
        if self.connection.readonly {
            return;
        }
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.request_id.is_some() || !preview.edit.accepts_changes() || preview.edit.panel().is_some() {
            return;
        }
        let Some((row, column)) = preview.edit.selected_cell() else {
            return;
        };
        let (Some(result), Some(info)) = (&preview.result, &preview.table_info) else {
            preview.edit.error = Some("Table data or structure is still loading".to_owned());
            return;
        };
        let staged = match value {
            PickedValue::Text(text) => preview.edit.stage_edit(result, info, row, column, text),
            PickedValue::Null => preview.edit.stage_null(result, info, row, column),
        };
        match staged {
            Ok(()) => preview.table_state = None,
            Err(error) => preview.edit.error = Some(error),
        }
    }

    pub(super) fn stage_selected_preview_cell_as_null(&mut self) {
        self.stage_picked_value(&PickedValue::Null);
    }
}
