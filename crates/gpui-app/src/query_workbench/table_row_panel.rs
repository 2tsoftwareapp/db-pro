//! Opening, staging and closing the panel that adds or changes rows, and ticking rows for it.

use gpui_kit::component::input::InputState;
use gpui_kit::{App, Context, Entity, Window};

use super::table_data_preview::{visible_preview_rows, TableDataPreview};
use super::table_links::referencing_tables;
use super::QueryWorkbench;
use crate::app::notifications::FeedbackLevel;

const STILL_LOADING: &str = "Table data or structure is still loading";
const EXPORT_RUNNING: &str = "Wait for the export to finish, or stop it, before editing rows.";

impl QueryWorkbench {
    pub(super) fn toggle_row_check(&mut self, row: usize, cx: &mut Context<Self>) {
        self.change_checked_rows(cx, |preview, _| preview.selection.toggle_checked(row));
    }

    /// Ticks every row on screen, or none when all of them are ticked.
    pub(super) fn toggle_all_row_checks(&mut self, cx: &mut Context<Self>) {
        self.change_checked_rows(cx, |preview, cx| {
            let rows = visible_preview_rows(preview, cx);
            let all = rows.iter().all(|row| preview.selection.checked().contains(row));
            preview.selection.set_checked(if all { Vec::new() } else { rows });
        });
    }

    fn change_checked_rows(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut TableDataPreview, &App)) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.edit.has_open_draft() {
            return;
        }
        change(preview, cx);
        if let Some(table) = &preview.table_state {
            let selection = preview.selection.clone();
            table.update(cx, |table, cx| {
                table.delegate_mut().set_selection(selection);
                cx.notify();
            });
        }
        cx.notify();
    }

    /// The preview, when a form may open over it now.
    fn preview_for_new_form(&mut self, cx: &mut Context<Self>) -> Option<&mut TableDataPreview> {
        if self.connection.readonly {
            return None;
        }
        // Opening a form closes the Export panel, which would hide a running export.
        if self.panel_export_running() {
            match &mut self.table_preview {
                Some(preview) => preview.edit.error = Some(EXPORT_RUNNING.to_owned()),
                None => self.push_toast(FeedbackLevel::Warning, "Export running", EXPORT_RUNNING),
            }
            cx.notify();
            return None;
        }
        self.table_preview.as_mut().filter(|preview| {
            preview.request_id.is_none() && preview.edit.accepts_changes() && !preview.edit.has_open_draft()
        })
    }

    /// A row panel and the Export panel both show beside the grid; once a row panel has opened,
    /// close the other so they never stack side by side. A request that opens nothing leaves the
    /// Export panel alone. Focus stays with the new form.
    fn close_export_panel_if_row_panel_opened(&mut self, cx: &mut Context<Self>) {
        let opened = self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.edit.has_open_draft());
        if opened && self.export_panel_visible() {
            self.export_panel = None;
            cx.notify();
        }
    }

    pub(super) fn begin_table_preview_insert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = self.preview_for_new_form(cx) else {
            return;
        };
        match &preview.table_info {
            Some(info) => preview.edit.open_insert_form(&info.columns, window, cx),
            None => preview.edit.error = Some(STILL_LOADING.to_owned()),
        }
        preview.table_state = None;
        self.close_export_panel_if_row_panel_opened(cx);
    }

    pub(super) fn begin_batch_insert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = self.preview_for_new_form(cx) else {
            return;
        };
        match &preview.table_info {
            Some(info) => preview.edit.open_batch_form(&info.columns, window, cx),
            None => preview.edit.error = Some(STILL_LOADING.to_owned()),
        }
        preview.table_state = None;
        self.close_export_panel_if_row_panel_opened(cx);
    }

    pub(super) fn begin_rows_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = self.preview_for_new_form(cx) else {
            return;
        };
        let (Some(result), Some(info)) = (&preview.result, &preview.table_info) else {
            preview.edit.error = Some(STILL_LOADING.to_owned());
            return;
        };
        let rows = preview.selection.target_rows();
        match preview.edit.open_update_form((result, info), &rows, window, cx) {
            // The ticks show which rows the form is about while it is open.
            Ok(()) => preview.selection.set_checked(rows),
            Err(error) => preview.edit.error = Some(error),
        }
        preview.table_state = None;
        self.close_export_panel_if_row_panel_opened(cx);
    }

    pub(super) fn use_typed_field_value(&mut self, index: usize, input: &Entity<InputState>) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.use_typed_field_value(index, input);
        }
    }

    pub(super) fn cycle_field_mode(&mut self, index: usize) {
        if let Some(preview) = &mut self.table_preview {
            preview.edit.cycle_field_mode(index);
        }
    }

    pub(super) fn check_batch_rows(&mut self, cx: &App) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if let (Some(info), Some(form)) = (&preview.table_info, preview.edit.batch_form_mut()) {
            form.check(&info.columns, cx);
        }
    }

    pub(super) fn set_generated_row_count(&mut self, count: usize) {
        let form = self
            .table_preview
            .as_mut()
            .and_then(|preview| preview.edit.batch_form_mut());
        if let Some(form) = form {
            form.count = count;
        }
    }

    /// Stages what the panel holds and shows the statements that would run.
    pub(super) fn stage_row_panel(&mut self, cx: &App) {
        if self.connection.readonly {
            return;
        }
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.request_id.is_some() || !preview.edit.accepts_changes() {
            return;
        }
        let (Some(result), Some(info)) = (&preview.result, &preview.table_info) else {
            preview.edit.error = Some(STILL_LOADING.to_owned());
            return;
        };
        match preview.edit.stage_panel(result, info, cx) {
            Ok(()) => {
                preview.edit.review_open = preview.edit.staged_count() > 0;
                self.close_row_panel();
            }
            Err(error) => preview.edit.error = Some(error),
        }
    }

    pub(super) fn close_row_panel(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let unanswered = preview.edit.close_panel();
        preview.table_state = None;
        if let Some(request_id) = unanswered {
            self.cancel_table_fill(request_id);
        }
    }

    /// Tables whose rows may point at the ones of the open table.
    pub(super) fn referencing_tables(&self, preview: &TableDataPreview) -> Vec<String> {
        if !preview.edit.delete_confirmation_open() {
            return Vec::new();
        }
        let summary = self.active_tab().query_schema.summary.as_deref();
        preview
            .table_info
            .as_ref()
            .map_or_else(Vec::new, |info| referencing_tables(info, summary))
    }
}
