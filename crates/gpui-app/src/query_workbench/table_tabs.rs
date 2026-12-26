//! Table Data tabs that live beside query tabs.
//!
//! The visible table is `QueryWorkbench::table_preview`; every other open table is parked in
//! `parked_previews` and swapped in on activation, so all single-preview code keeps working.
//! A table with staged edits can never be parked, so a parked preview never hides unsaved work.

use db_pro_protocol::{RequestId, UiEvent};

use gpui_kit::{Context, Window};

use super::table_data_preview::{TableDataPreview, TablePreviewMode};
use super::QueryWorkbench;

/// `(schema, table)` identifies one open table tab.
pub(super) type TableTabKey = (String, String);

const LEAVE_MESSAGE: &str = "Submit or revert the staged changes before leaving this table";

fn key_of(preview: &TableDataPreview) -> TableTabKey {
    (preview.schema.clone(), preview.table.clone())
}

pub(super) fn has_unsaved_edits(preview: &TableDataPreview) -> bool {
    has_unsaved_rows(preview) || preview.properties.has_unsaved_changes()
}

pub(super) fn has_unsaved_rows(preview: &TableDataPreview) -> bool {
    preview.edit.staged_count() > 0 || preview.edit.has_open_draft() || preview.edit.is_pending()
}

/// Says on the view that holds the edits why the table stays open.
fn refuse_leaving(preview: &mut TableDataPreview, message: &str) {
    if has_unsaved_rows(preview) {
        preview.edit.error = Some(message.to_owned());
    }
    if preview.properties.has_unsaved_changes() {
        preview.properties.refuse_leaving();
        // Row edits have their own bar; structure edits are only visible on their view.
        if !has_unsaved_rows(preview) {
            preview.mode = TablePreviewMode::Properties;
        }
    }
}

/// Request id carried by the events a table preview consumes.
pub(super) fn table_event_request_id(event: &UiEvent) -> Option<RequestId> {
    match event {
        UiEvent::TableInfoLoaded { request_id, .. }
        | UiEvent::TableDataLoaded { request_id, .. }
        | UiEvent::TableDdlLoaded { request_id, .. }
        | UiEvent::TablePropertiesLoaded { request_id, .. }
        | UiEvent::QueryFailed { request_id, .. } => Some(*request_id),
        _ => None,
    }
}

/// Tab titles: the table name, qualified with its schema only when two open tabs would clash.
pub(super) fn table_tab_labels(order: &[TableTabKey]) -> Vec<String> {
    order
        .iter()
        .map(|(schema, table)| {
            if order.iter().filter(|(_, other)| other == table).count() > 1 {
                format!("{schema}.{table}")
            } else {
                table.clone()
            }
        })
        .collect()
}

impl QueryWorkbench {
    pub(super) fn active_table_key(&self) -> Option<TableTabKey> {
        self.table_preview.as_ref().map(key_of)
    }

    /// The visible table followed by every parked one.
    pub(super) fn all_table_previews(&self) -> impl Iterator<Item = &TableDataPreview> {
        self.table_preview.iter().chain(self.parked_previews.iter())
    }

    /// Moves the visible table into the background. Refuses (and says why on the table) while
    /// it has staged or in-flight edits.
    pub(super) fn park_table_preview(&mut self, blocked_message: &str) -> bool {
        let Some(preview) = &mut self.table_preview else {
            return true;
        };
        if has_unsaved_edits(preview) {
            refuse_leaving(preview, blocked_message);
            return false;
        }
        if let Some(preview) = self.table_preview.take() {
            self.parked_previews.push(preview);
        }
        true
    }

    pub(super) fn take_parked_preview(&mut self, key: &TableTabKey) -> Option<TableDataPreview> {
        let position = self.parked_previews.iter().position(|p| key_of(p) == *key)?;
        Some(self.parked_previews.remove(position))
    }

    /// Brings an already-open table to the front; false when it is unknown or edits block leaving.
    pub(super) fn activate_table_tab(&mut self, key: &TableTabKey) -> bool {
        if self.active_table_key().as_ref() == Some(key) {
            return true;
        }
        if !self.parked_previews.iter().any(|p| key_of(p) == *key) || !self.park_table_preview(LEAVE_MESSAGE) {
            return false;
        }
        self.table_preview = self.take_parked_preview(key);
        self.ensure_table_ddl();
        true
    }

    pub(super) fn activate_table_tab_at(&mut self, order_index: usize) {
        if let Some(key) = self.table_tab_order.get(order_index).cloned() {
            self.activate_table_tab(&key);
        }
    }

    /// Switches to a query tab, hiding the visible table behind it unless it has unsaved edits.
    pub(super) fn activate_query_tab(&mut self, index: usize) {
        if self.park_table_preview(LEAVE_MESSAGE) {
            self.select_query_tab(index);
        }
    }

    /// Closes a tab, after asking when that would lose staged changes.
    pub(super) fn request_close_table_tab(&mut self, key: &TableTabKey, window: &mut Window, cx: &mut Context<Self>) {
        let is_active = self.active_table_key().as_ref() == Some(key);
        let asks = is_active
            && self
                .table_preview
                .as_ref()
                .is_some_and(|preview| preview.edit.staged_count() > 0 && !preview.edit.is_pending());
        if asks {
            self.open_table_discard_dialog(true, window, cx);
        } else {
            self.close_table_tab(key);
        }
    }

    pub(super) fn close_table_tab(&mut self, key: &TableTabKey) {
        if self.active_table_key().as_ref() == Some(key) {
            if let Some(preview) = &mut self.table_preview {
                if has_unsaved_edits(preview) {
                    refuse_leaving(preview, "Stage, save, or discard table changes before closing this tab");
                    return;
                }
            }
            self.table_preview = None;
        } else {
            self.parked_previews.retain(|p| key_of(p) != *key);
        }
        self.table_tab_order.retain(|k| k != key);
    }

    /// Routes a table event to the visible table, or to the parked table that issued the request.
    pub(super) fn on_table_preview_event(&mut self, event: &UiEvent) -> bool {
        if self.on_active_table_preview_event(event) {
            return true;
        }
        let Some(request_id) = table_event_request_id(event) else {
            return false;
        };
        let Some(position) = self.parked_previews.iter().position(|p| {
            p.request_id == Some(request_id)
                || p.table_info_request == Some(request_id)
                || p.ddl.request == Some(request_id)
                || p.properties.owns_request(request_id)
        }) else {
            return false;
        };
        let parked = self.parked_previews.remove(position);
        let active = self.table_preview.replace(parked);
        let handled = self.on_active_table_preview_event(event);
        if let Some(parked) = std::mem::replace(&mut self.table_preview, active) {
            self.parked_previews.insert(position, parked);
        }
        handled
    }
}

#[cfg(test)]
#[path = "tests/table_tabs_tests.rs"]
mod tests;
