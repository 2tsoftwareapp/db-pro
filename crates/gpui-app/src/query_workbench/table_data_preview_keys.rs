//! Keyboard handling for the table data preview grid.

use gpui_kit::{Context, KeyDownEvent, Modifiers, Window};

use super::table_data_grid::{navigate_cell, CellMove};
use super::table_data_preview::{self, TableDataPreview, TablePreviewMode};
use super::QueryWorkbench;

impl QueryWorkbench {
    fn handle_table_preview_escape(&mut self) -> bool {
        if self.value_inspector.is_some() {
            self.value_inspector = None;
            return true;
        }
        let Some(preview) = self.table_preview.as_mut() else {
            return false;
        };
        if preview.edit.editing_cell().is_some() {
            preview.edit.cancel_edit();
            return true;
        }
        if preview.record_inspector_row.take().is_some() {
            return true;
        }
        if preview.edit.insert_form().is_some() {
            preview.edit.cancel_insert_form();
            return true;
        }
        if preview.edit.editing_cell().is_none() && preview.edit.staged_count() == 0 {
            self.close_table_preview();
            return true;
        }
        false
    }

    pub(super) fn handle_table_preview_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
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
        if key == "escape" {
            return self.handle_table_preview_escape();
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
        if editing {
            self.handle_preview_editing_key(&key, modifiers.shift, cx)
        } else {
            self.handle_preview_navigation_key(&key, modifiers.shift)
        }
    }

    /// Shortcuts that need the platform's primary modifier (⌘ on macOS, Ctrl elsewhere).
    fn handle_preview_shortcut(&mut self, key: &str, shift: bool, cx: &mut Context<Self>) -> bool {
        match key {
            "c" => self.copy_table_preview_selection(shift, cx),
            "v" => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.paste_table_preview_cells(&text);
                }
            }
            "a" => self.select_all_preview_cells(cx),
            "s" => self.apply_table_preview_edits(),
            "n" if shift => self.stage_selected_preview_cell_as_null(),
            "r" if shift => self.toggle_preview_record_mode(),
            _ => return false,
        }
        true
    }

    fn handle_preview_editing_key(&mut self, key: &str, shift: bool, cx: &mut Context<Self>) -> bool {
        match key {
            "enter" => self.stage_table_preview_cell_edit(cx),
            "tab" if shift => self.stage_and_edit_adjacent_cell(CellMove::Previous, cx),
            "tab" => self.stage_and_edit_adjacent_cell(CellMove::Next, cx),
            _ => return false,
        }
        true
    }

    fn handle_preview_navigation_key(&mut self, key: &str, shift: bool) -> bool {
        if let Some(movement) = arrow_movement(key).filter(|_| shift) {
            return self.extend_preview_selection(movement);
        }
        match key {
            "delete" => self.toggle_table_preview_selected_row_delete(),
            "enter" | "f2" => self.begin_table_preview_cell_edit(),
            _ => return false,
        }
        true
    }

    fn select_all_preview_cells(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let (_, columns) = result_size(preview);
        let visible_rows = table_data_preview::visible_preview_rows(preview, cx);
        if preview.quick_filter.read(cx).value().trim().is_empty() {
            preview.selection.select_all(visible_rows.len(), columns);
        } else {
            preview.selection.select_visible_rows(&visible_rows, columns);
        }
        if let Some(&row) = visible_rows.first().filter(|_| columns > 0) {
            preview.edit.select_cell(row, 0);
        }
        if let Some(table) = &preview.table_state {
            let selection = preview.selection.clone();
            table.update(cx, |table, cx| {
                table.delegate_mut().set_selection(selection);
                table.refresh(cx);
            });
        }
    }

    fn stage_selected_preview_cell_as_null(&mut self) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if let Some((row, column)) = preview.edit.selected_cell() {
            preview.edit.begin_edit(row, column);
            self.stage_table_preview_cell_as_null();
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

    fn inspect_active_preview_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active_cell = self
            .table_preview
            .as_ref()
            .and_then(|preview| preview.edit.editing_cell().or_else(|| preview.edit.selected_cell()));
        if let Some((row, column)) = active_cell {
            self.open_table_preview_cell_inspector(row, column, window, cx);
        }
    }

    /// Returns whether a preview was there to handle the movement.
    fn extend_preview_selection(&mut self, movement: CellMove) -> bool {
        let Some(preview) = &mut self.table_preview else {
            return false;
        };
        let (rows, columns) = result_size(preview);
        let target = preview
            .edit
            .selected_cell()
            .and_then(|(row, column)| navigate_cell(row, column, rows, columns, movement));
        if let Some((row, column)) = target {
            preview.selection.select_cell(row, column, true, false);
            preview.edit.select_cell(row, column);
            preview.record_view_row = row;
            preview.table_state = None;
        }
        true
    }

    fn stage_and_edit_adjacent_cell(&mut self, movement: CellMove, cx: &mut Context<Self>) {
        let editing_cell = self
            .table_preview
            .as_ref()
            .and_then(|preview| preview.edit.editing_cell());
        self.stage_table_preview_cell_edit(cx);
        let Some((row, column)) = editing_cell else {
            return;
        };
        let (rows, columns) = self.table_preview.as_ref().map_or((0, 0), result_size);
        if let Some((row, column)) = navigate_cell(row, column, rows, columns, movement) {
            self.select_table_preview_cell(row, column, cx);
            self.begin_table_preview_cell_edit();
        }
    }
}

fn result_size(preview: &TableDataPreview) -> (usize, usize) {
    preview
        .result
        .as_ref()
        .map_or((0, 0), |result| (result.rows.len(), result.columns.len()))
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
