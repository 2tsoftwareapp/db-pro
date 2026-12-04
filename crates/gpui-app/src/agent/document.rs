//! The query tab the Agent reads, and the only path by which it may change it.

use db_pro_core::domain::agent::{AgentDocumentSnapshot, AgentToolOutput};
use gpui_kit::{Context, Entity, Window};

use super::model::AgentPendingConfirmation;
use super::AgentPanel;
use crate::query_workbench::QueryWorkbench;

/// An applied patch plus what is needed to undo it if the runtime never hears about it.
pub(super) struct AppliedPatch {
    pub(super) output: AgentToolOutput,
    tab_id: String,
    before: AgentDocumentSnapshot,
}

impl AgentPanel {
    pub(crate) fn attach_query(&mut self, query: Entity<QueryWorkbench>) {
        self.query = Some(query);
    }

    /// Called when the panel is shown. The editor is hidden while the Agent is on screen,
    /// so the snapshot stays current until the user leaves.
    pub(crate) fn sync_document(&mut self, cx: &mut Context<Self>) {
        let Some(query) = &self.query else {
            return;
        };
        let (tab_id, sql) = query.read(cx).active_document(cx);
        if self.document_tab.as_deref() != Some(tab_id.as_str()) || self.document.sql != sql {
            self.document_tab = Some(tab_id);
            self.document.document_version += 1;
            self.document.cursor_offset = sql.len();
            self.document.sql = sql;
            cx.notify();
        }
    }

    pub(super) fn apply_patch(
        &mut self,
        pending: &AgentPendingConfirmation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<AppliedPatch, String> {
        let Some(AgentToolOutput::PatchPreview { patch, .. }) = &pending.preview else {
            return Err("The patch preview is not available.".to_owned());
        };
        let (Some(query), Some(tab_id)) = (self.query.clone(), self.document_tab.clone()) else {
            return Err("The query tab is not available.".to_owned());
        };
        let before = self.document.clone();
        let sql = patch
            .apply_to(&before.document_id, before.document_version, &before.sql)
            .map_err(|_| "The patch no longer matches the query text.".to_owned())?;
        let replaced = query.update(cx, |query, cx| {
            query.replace_document(&tab_id, &before.sql, &sql, window, cx)
        });
        if !replaced {
            return Err("The query changed after the Agent read it. Ask again.".to_owned());
        }
        self.document.document_version += 1;
        self.document.cursor_offset = patch.range.0 + patch.replacement.len();
        self.document.sql = sql;
        Ok(AppliedPatch {
            output: AgentToolOutput::PatchApplied {
                document_id: patch.document_id.clone(),
                new_version: self.document.document_version,
                range: patch.range,
            },
            tab_id,
            before,
        })
    }

    pub(super) fn revert_patch(&mut self, applied: &AppliedPatch, window: &mut Window, cx: &mut Context<Self>) {
        let Some(query) = self.query.clone() else {
            return;
        };
        let current = self.document.sql.clone();
        let reverted = query.update(cx, |query, cx| {
            query.replace_document(&applied.tab_id, &current, &applied.before.sql, window, cx)
        });
        if reverted {
            self.document = applied.before.clone();
        }
    }
}
