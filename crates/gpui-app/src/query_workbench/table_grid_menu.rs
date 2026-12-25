//! Right-click menu of the data grid.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{Context, WeakEntity, Window};

use super::table_data_edit::review::RowState;
use super::QueryWorkbench;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GridMenuAction {
    Copy,
    CopyWithHeaders,
    Paste,
    EditCell,
    SetNull,
    Inspect,
    FilterValue,
    DuplicateRow,
    RevertRow,
    Refresh,
    DeleteRow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GridMenuEntry {
    pub(super) label: &'static str,
    pub(super) action: GridMenuAction,
    pub(super) enabled: bool,
    /// Whether a separator goes in front of it.
    pub(super) starts_group: bool,
}

/// The menu of one row; `can_edit` covers the connection, the key and unsent changes.
pub(super) fn grid_menu_entries(state: RowState, can_edit: bool) -> Vec<GridMenuEntry> {
    use GridMenuAction as Action;
    let entry = |label, action, enabled| GridMenuEntry {
        label,
        action,
        enabled,
        starts_group: false,
    };
    let group = |entry| GridMenuEntry {
        starts_group: true,
        ..entry
    };
    let deleted = state == RowState::Deleted;
    let can_change = can_edit && !deleted;
    let mut entries = vec![
        entry("Copy", Action::Copy, true),
        entry("With Headers", Action::CopyWithHeaders, true),
        entry("Paste", Action::Paste, can_change),
        group(entry("Edit Cell", Action::EditCell, can_change)),
        entry("Set NULL", Action::SetNull, can_change),
        entry("View Value", Action::Inspect, true),
        entry("Filter Value", Action::FilterValue, true),
        group(entry("Duplicate", Action::DuplicateRow, can_edit)),
    ];
    if state != RowState::Clean {
        entries.push(entry("Revert Row", Action::RevertRow, can_edit));
    }
    entries.push(entry("Refresh", Action::Refresh, true));
    if !deleted {
        entries.push(group(entry(
            "Delete Row",
            Action::DeleteRow,
            can_edit && state == RowState::Clean,
        )));
    }
    entries
}

pub(super) fn build_grid_menu(
    menu: PopupMenu,
    entries: Vec<GridMenuEntry>,
    workbench: &WeakEntity<QueryWorkbench>,
) -> PopupMenu {
    entries.into_iter().fold(menu, |menu, entry| {
        let workbench = workbench.clone();
        let mut item = PopupMenuItem::new(entry.label).disabled(!entry.enabled);
        if entry.action == GridMenuAction::DeleteRow {
            item = item.danger();
        }
        let item = item.on_click(move |_, window, cx| {
            let _ = workbench.update(cx, |this, cx| {
                this.run_grid_menu_action(entry.action, window, cx);
                cx.notify();
            });
        });
        let menu = if entry.starts_group { menu.separator() } else { menu };
        menu.item(item)
    })
}

impl QueryWorkbench {
    fn run_grid_menu_action(&mut self, action: GridMenuAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            GridMenuAction::Copy => self.copy_table_preview_selection(false, cx),
            GridMenuAction::CopyWithHeaders => self.copy_table_preview_selection(true, cx),
            GridMenuAction::Paste => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.paste_table_preview_cells(&text, cx);
                }
            }
            GridMenuAction::EditCell => self.begin_table_preview_cell_edit(),
            GridMenuAction::SetNull => self.stage_selected_preview_cell_as_null(),
            GridMenuAction::Inspect => self.inspect_active_preview_cell(window, cx),
            GridMenuAction::FilterValue => self.filter_table_preview_by_selected_value(window, cx),
            GridMenuAction::DuplicateRow => self.duplicate_selected_table_preview_row(window, cx),
            GridMenuAction::RevertRow => self.revert_selected_table_row(),
            GridMenuAction::Refresh => self.reload_table_preview(),
            GridMenuAction::DeleteRow => self.toggle_table_preview_selected_row_delete(),
        }
    }
}

#[cfg(test)]
#[path = "tests/table_grid_menu_tests.rs"]
mod tests;
