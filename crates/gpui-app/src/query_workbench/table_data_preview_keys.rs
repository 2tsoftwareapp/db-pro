//! Keyboard handling for the table data preview grid.

use gpui_kit::{Context, KeyDownEvent, Modifiers, Window};

use super::table_data_grid::{navigate_shown, CellMove};
use super::table_data_preview::{self, TablePreviewMode};
use super::QueryWorkbench;

impl QueryWorkbench {
    /// Closes the innermost thing that is open, or returns false when only the grid is left.
    pub(super) fn handle_table_preview_escape(&mut self) -> bool {
        if self.value_inspector.is_some() {
            self.value_inspector = None;
            return true;
        }
        let Some(preview) = self.table_preview.as_mut() else {
            return false;
        };
        if preview.edit.editing_cell().is_some() {
            preview.edit.cancel_edit();
            preview.table_state = None;
            return true;
        }
        if preview.edit.delete_confirmation_open() {
            preview.edit.close_delete_confirmation();
            return true;
        }
        if preview.edit.panel().is_some() {
            self.close_row_panel();
            return true;
        }
        if preview.edit.review_open {
            preview.edit.review_open = false;
            preview.edit.return_focus = true;
            return true;
        }
        false
    }

    /// The filter boxes and the row search type into themselves, so only Escape and Save leave them.
    fn handle_filter_box_key(&mut self, key: &str, modifiers: &Modifiers) -> bool {
        if has_primary_modifier(modifiers) && key == "s" {
            self.save_table_preview_edits();
            return true;
        }
        let Some(preview) = self.table_preview.as_mut().filter(|_| key == "escape") else {
            return false;
        };
        preview.edit.return_focus = true;
        preview.table_state = None;
        true
    }

    pub(super) fn handle_table_preview_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // The grid is hidden behind the properties, so its shortcuts must not reach it.
        if self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.mode == TablePreviewMode::Properties)
        {
            return false;
        }
        let key = event.keystroke.key.to_ascii_lowercase();
        let modifiers = &event.keystroke.modifiers;
        let on_ddl = self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.mode == TablePreviewMode::Ddl);
        if on_ddl {
            // The grid is out of sight, so its editing keys must not reach it.
            if key == "escape" {
                self.set_table_preview_mode(TablePreviewMode::Data);
            }
            return key == "escape";
        }
        if self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.filter_box_focused(window, cx))
        {
            return self.handle_filter_box_key(&key, modifiers);
        }
        if key == "escape" {
            return self.handle_table_preview_escape();
        }
        if self.preview_form_has_keyboard() {
            return self.handle_form_key(&key, modifiers);
        }
        if has_primary_modifier(modifiers) && self.handle_preview_shortcut(&key, modifiers.shift, cx) {
            return true;
        }
        if modifiers.shift && key == "enter" {
            self.inspect_active_preview_cell(window, cx);
            return true;
        }
        let editing = self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.edit.editing_cell().is_some());
        if !editing {
            return self.handle_preview_navigation_key(&key, modifiers.shift, cx);
        }
        if key == "enter" {
            self.stage_table_preview_cell_edit(cx);
        }
        key == "enter"
    }

    /// The panel beside the grid and the delete question are typed into, so grid shortcuts wait.
    fn preview_form_has_keyboard(&self) -> bool {
        self.table_preview
            .as_ref()
            .is_some_and(|preview| preview.edit.panel().is_some() || preview.edit.delete_confirmation_open())
    }

    /// Save answers with what is still open.
    fn handle_form_key(&mut self, key: &str, modifiers: &Modifiers) -> bool {
        let saves = has_primary_modifier(modifiers) && key == "s";
        if saves {
            self.save_table_preview_edits();
        }
        saves
    }

    /// Enter stages and Escape gives up, while the cell editor has the keyboard.
    pub(super) fn handle_inline_editor_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event.keystroke.key.as_str() {
            "enter" => {
                self.stage_table_preview_cell_edit(cx);
                true
            }
            "escape" => self.handle_table_preview_escape(),
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }

    /// Shortcuts that need the platform's primary modifier (⌘ on macOS, Ctrl elsewhere).
    fn handle_preview_shortcut(&mut self, key: &str, shift: bool, cx: &mut Context<Self>) -> bool {
        match key {
            "c" => self.copy_table_preview_selection(shift, cx),
            "v" => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.paste_table_preview_cells(&text, cx);
                }
            }
            "a" => self.select_all_preview_cells(cx),
            "s" => self.save_table_preview_edits(),
            "n" if shift => self.stage_selected_preview_cell_as_null(),
            "r" if shift => self.toggle_preview_record_mode(),
            _ => return false,
        }
        true
    }

    fn handle_preview_navigation_key(&mut self, key: &str, shift: bool, cx: &Context<Self>) -> bool {
        if let Some(movement) = arrow_movement(key).filter(|_| shift) {
            return self.extend_preview_selection(movement, cx);
        }
        match key {
            "delete" => self.toggle_target_rows_delete(),
            "enter" | "f2" => self.begin_table_preview_cell_edit(),
            _ => return false,
        }
        true
    }

    fn select_all_preview_cells(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let columns = preview.result.as_ref().map_or(0, |result| result.columns.len());
        let first_column = preview.visible_columns().first().copied().unwrap_or(0);
        let visible_rows = table_data_preview::visible_preview_rows(preview, cx);
        if preview.quick_filter.read(cx).value().trim().is_empty() {
            preview.selection.select_all(visible_rows.len(), columns);
        } else {
            preview.selection.select_visible_rows(&visible_rows, columns);
        }
        if let Some(&row) = visible_rows.first().filter(|_| columns > 0) {
            preview.edit.select_cell(row, first_column);
        }
        if let Some(table) = &preview.table_state {
            let selection = preview.selection.clone();
            table.update(cx, |table, cx| {
                table.delegate_mut().set_selection(selection);
                cx.notify();
            });
        }
    }

    fn toggle_preview_record_mode(&mut self) {
        let Some(preview) = &self.table_preview else {
            return;
        };
        let mode = if preview.mode == TablePreviewMode::Record {
            TablePreviewMode::Data
        } else {
            TablePreviewMode::Record
        };
        self.set_table_preview_mode(mode);
    }

    pub(super) fn inspect_active_preview_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active_cell = self
            .table_preview
            .as_ref()
            .and_then(|preview| preview.edit.editing_cell().or_else(|| preview.edit.selected_cell()));
        if let Some((row, column)) = active_cell {
            self.open_table_preview_cell_inspector(row, column, window, cx);
        }
    }

    /// Returns whether a preview was there to handle the movement.
    fn extend_preview_selection(&mut self, movement: CellMove, cx: &Context<Self>) -> bool {
        let Some(preview) = &mut self.table_preview else {
            return false;
        };
        let rows = table_data_preview::visible_preview_rows(preview, cx);
        let columns = preview.visible_columns();
        let target = preview
            .edit
            .selected_cell()
            .and_then(|cell| navigate_shown(cell, &rows, &columns, movement));
        if let Some((row, column)) = target {
            preview.selection.select_cell(row, column, Some(&columns), false);
            preview.edit.select_cell(row, column);
            preview.record_view_row = row;
            preview.table_state = None;
        }
        true
    }

    pub(super) fn stage_and_edit_adjacent_cell(&mut self, movement: CellMove, cx: &mut Context<Self>) {
        let editing_cell = self
            .table_preview
            .as_ref()
            .and_then(|preview| preview.edit.editing_cell());
        self.stage_table_preview_cell_edit(cx);
        let (Some(cell), Some(preview)) = (editing_cell, &self.table_preview) else {
            return;
        };
        if preview.edit.has_open_draft() {
            return;
        }
        let rows = table_data_preview::visible_preview_rows(preview, cx);
        if let Some((row, column)) = navigate_shown(cell, &rows, &preview.visible_columns(), movement) {
            self.select_table_preview_cell(row, column, cx);
            self.begin_table_preview_cell_edit();
        }
        cx.notify();
    }
}

fn has_primary_modifier(modifiers: &Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.platform && !modifiers.control
    } else {
        modifiers.control && !modifiers.platform
    }
}

fn arrow_movement(key: &str) -> Option<CellMove> {
    match key {
        "up" => Some(CellMove::Up),
        "down" => Some(CellMove::Down),
        "left" => Some(CellMove::Left),
        "right" => Some(CellMove::Right),
        _ => None,
    }
}

#[cfg(test)]
#[path = "tests/table_data_preview_keys_tests.rs"]
mod tests;
