//! AI Fill: values suggested by the configured provider, asked for by an explicit click.
//!
//! Suggestions only land in the form. They are checked like typed values and are staged and
//! reviewed before anything reaches the database.

use db_pro_protocol::{RequestId, UiCommand, UiEvent};
use gpui_kit::{App, Context};

use super::table_data_edit::panel::{FillState, FillTarget};
use super::table_review_actions::CHANNEL_CLOSED;
use super::QueryWorkbench;

/// What a request sends, in the words shown before the first one.
pub(super) fn egress_note(sends_rows: bool) -> &'static str {
    if sends_rows {
        "Sends the table structure, what you typed here and up to 5 loaded rows to your AI provider."
    } else {
        "Sends the table structure and what you typed here to your AI provider. No stored rows are sent."
    }
}

impl QueryWorkbench {
    fn fill_state(&mut self) -> Option<&mut FillState> {
        let panel = self.table_preview.as_mut()?.edit.panel_mut()?;
        Some(&mut panel.fill)
    }

    /// Nothing leaves the machine until the note about it has been accepted once.
    pub(super) fn request_table_fill(&mut self, target: FillTarget, cx: &mut Context<Self>) {
        let allowed = self.table_fill_allowed;
        let Some(fill) = self.fill_state().filter(|fill| fill.pending.is_none()) else {
            return;
        };
        fill.asking = (!allowed).then(|| target.clone());
        fill.error = None;
        if allowed {
            if let Err(error) = self.send_table_fill(target, cx) {
                if let Some(fill) = self.fill_state() {
                    fill.error = Some(error);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn allow_table_fill(&mut self, cx: &mut Context<Self>) {
        self.table_fill_allowed = true;
        if let Some(target) = self.fill_state().and_then(|fill| fill.asking.take()) {
            self.request_table_fill(target, cx);
        }
    }

    fn send_table_fill(&mut self, target: FillTarget, cx: &App) -> Result<(), String> {
        let preview = self.table_preview.as_mut().ok_or("The table was closed")?;
        let info = preview
            .table_info
            .as_ref()
            .ok_or("The table structure is still loading")?;
        let mut fill = preview.edit.build_fill(&target, info, preview.result.as_ref(), cx)?;
        fill.driver.clone_from(&self.connection.driver);
        let request_id = self.bridge.next_request_id();
        self.bridge
            .send(UiCommand::RequestTableFill { request_id, fill })
            .map_err(|_| CHANNEL_CLOSED.to_owned())?;
        preview.edit.fill_sent(request_id, target, cx);
        Ok(())
    }

    pub(super) fn stop_table_fill(&mut self, cx: &mut Context<Self>) {
        let stopped = self.fill_state().and_then(|fill| {
            fill.asking = None;
            fill.pending.take()
        });
        if let Some(pending) = stopped {
            self.cancel_table_fill(pending.request_id);
        }
        cx.notify();
    }

    pub(super) fn cancel_table_fill(&mut self, request_id: RequestId) {
        // Its answer is ignored in any case; a closed channel has nothing left to cancel.
        let _ = self.bridge.send(UiCommand::CancelTableFill { request_id });
    }

    pub(super) fn toggle_example_rows(&mut self, sends_rows: bool) {
        if let Some(fill) = self.fill_state() {
            fill.sends_rows = sends_rows;
        }
    }

    pub(super) fn handle_table_fill_event(&mut self, event: &UiEvent) -> bool {
        let (request_id, answer) = match event {
            UiEvent::TableFillReady { request_id, rows_json } => (*request_id, Ok(rows_json)),
            UiEvent::TableFillFailed { request_id, message } => (*request_id, Err(message)),
            _ => return false,
        };
        let Some(fill) = self.fill_state() else {
            return false;
        };
        let Some(pending) = fill.pending.as_mut().filter(|pending| pending.request_id == request_id) else {
            return false;
        };
        match answer {
            Ok(rows_json) => pending.answer = Some(rows_json.clone()),
            Err(message) => {
                fill.pending = None;
                fill.error = Some(message.clone());
            }
        }
        true
    }
}
