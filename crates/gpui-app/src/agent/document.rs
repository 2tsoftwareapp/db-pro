//! The query tab the Agent reads, and the only path by which it may change it.

use db_pro_core::domain::agent::{
    AgentDocumentSnapshot, AgentRunId, AgentSessionState, AgentSqlPatch, AgentToolOutput,
};
use db_pro_core::domain::agent_workflow::AgentConfirmationKind;
use gpui_kit::{AppContext as _, Context, Entity, Window};

use super::model::AgentPendingConfirmation;
use super::{AgentPanel, TextareaState};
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

    /// Seeds an `ApplyPatch` confirmation with a sample NL-to-SQL draft, for a deterministic
    /// screenshot of the draft review card (bypassing a real provider round-trip).
    pub(crate) fn seed_capture_patch_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.document.sql.trim().is_empty() {
            self.document.sql = "SELECT * FROM public.orders;".to_owned();
        }
        let original = self.document.sql.clone();
        let proposed = [
            "SELECT",
            "  DATE_TRUNC('day', created_at)::date AS day,",
            "  status,",
            "  COUNT(*) AS order_count,",
            "  ROUND(SUM(total_cents) / 100.0, 2) AS gross_revenue_usd",
            "FROM public.orders",
            "WHERE created_at >= '2026-12-15'",
            "  AND status != 'cancelled'",
            "GROUP BY 1, 2",
            "ORDER BY 1 DESC;",
        ]
        .join("\n");
        let run_id = AgentRunId::new();
        self.active_run_id = Some(run_id);
        self.pending_confirmation = Some(AgentPendingConfirmation {
            run_id,
            kind: AgentConfirmationKind::ApplyPatch,
            preview: Some(AgentToolOutput::PatchPreview {
                patch: AgentSqlPatch {
                    document_id: self.document.document_id.clone(),
                    expected_version: self.document.document_version,
                    range: (0, original.len()),
                    replacement: proposed.clone(),
                },
                original,
                proposed: proposed.clone(),
            }),
            document_id: self.document.document_id.clone(),
            document_version: self.document.document_version,
            connection_id: Some(self.connection.id.clone()),
            schema: None,
            sql: None,
            request_hash: "capture-preview".to_owned(),
        });
        self.destructive_acknowledged = false;
        self.session_state = AgentSessionState::AwaitingConfirmation;
        self.patch_draft = Some(cx.new(|cx| TextareaState::new(window, cx).rows(10).default_value(proposed)));
        self.patch_draft_run_id = Some(run_id);
        self.patch_draft_request_hash = Some("capture-preview".to_owned());
    }
}
