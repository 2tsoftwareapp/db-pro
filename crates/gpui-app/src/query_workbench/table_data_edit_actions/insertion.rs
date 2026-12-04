use gpui_kit::{App, Context, Window};

use super::super::QueryWorkbench;

impl QueryWorkbench {
    pub(in crate::query_workbench) fn begin_table_preview_insert(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        {
            return;
        }
        let Some(columns) = preview.table_info.as_ref().map(|info| info.columns.clone()) else {
            preview.edit.error = Some("Table structure is still loading".to_owned());
            return;
        };
        preview.edit.open_insert_form(&columns, window, cx);
    }

    pub(in crate::query_workbench) fn cycle_table_preview_insert_mode(&mut self, index: usize) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.cycle_insert_field_mode(index);
        }
    }

    pub(in crate::query_workbench) fn stage_table_preview_insert(&mut self, cx: &App) {
        if self.connection.readonly {
            return;
        }
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        match preview.edit.stage_insert(cx) {
            Ok(()) => preview.table_state = None,
            Err(error) => preview.edit.error = Some(error),
        }
    }

    pub(in crate::query_workbench) fn cancel_table_preview_insert(&mut self) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.cancel_insert_form();
        }
    }
}
