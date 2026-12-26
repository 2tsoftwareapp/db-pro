//! Runs staged changes and ANALYZE on the server.

use db_pro_core::application::table_design::plan_analyze;
use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::table_design::DesignPlan;
use db_pro_protocol::UiCommand;
use gpui_kit::{Context, Window};

use super::editing::staged_plan;
use super::review::Review;
use super::{QueryWorkbench, Run, CHANNEL_CLOSED};

const UNKNOWN_DRIVER: &str = "This database engine is not supported here.";

impl QueryWorkbench {
    /// Structure changes run on their own session, so an open transaction or a running query on
    /// this connection could block them on its locks.
    pub(super) fn properties_apply_blocker(&self) -> Option<&'static str> {
        if self.connection.readonly {
            return Some("This connection is read-only.");
        }
        if self.sidebar.destroy_run.is_some() || self.is_table_design_running() {
            return Some("Another schema change is still running on this connection.");
        }
        if self
            .tabs
            .iter()
            .any(|tab| tab.running_request.is_some() || tab.in_transaction || tab.pending_transaction.is_some())
        {
            return Some("Finish running queries and commit or roll back open transactions first.");
        }
        let preview = self.table_preview.as_ref()?;
        super::super::table_tabs::has_unsaved_rows(preview)
            .then_some("Save or discard the edited rows of this table first.")
    }

    pub(in crate::query_workbench) fn is_table_design_running(&self) -> bool {
        self.all_table_previews().any(|preview| preview.properties.is_running())
    }

    pub(super) fn open_properties_review(&mut self, read_only: bool, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        if let Some(state) = self.properties_mut() {
            if state.has_open_edits() {
                state.notice = Some("Stage or reset the edits in the inspector first.".to_owned());
            } else {
                focus.focus(window, cx);
                state.notice = None;
                state.review = Some(Review {
                    read_only,
                    cascade: false,
                    error: None,
                    focus,
                });
            }
        }
        cx.notify();
    }

    pub(super) fn properties_review_plan(&self) -> Result<DesignPlan, String> {
        let state = &self.table_preview.as_ref().ok_or("No table is open.")?.properties;
        let cascade = state.review.as_ref().is_some_and(|review| review.cascade);
        staged_plan(state, self.properties_driver().ok_or(UNKNOWN_DRIVER)?, cascade)
    }

    pub(super) fn apply_properties_changes(&mut self, cx: &mut Context<Self>) {
        if self.properties_apply_blocker().is_some() {
            return;
        }
        let sent = self
            .properties_review_plan()
            .and_then(|plan| self.run_table_design(plan, false));
        if let Some(review) = self.properties_mut().and_then(|state| state.review.as_mut()) {
            review.error = sent.err();
        }
        cx.notify();
    }

    pub(super) fn run_table_analyze(&mut self, cx: &mut Context<Self>) {
        if self.properties_apply_blocker().is_some() {
            return;
        }
        let sent = self.analyze_plan().and_then(|plan| self.run_table_design(plan, true));
        if let Some(state) = self.properties_mut() {
            state.notice = sent.err();
        }
        cx.notify();
    }

    pub(super) fn analyze_plan(&self) -> Result<DesignPlan, String> {
        let driver: DriverType = self.properties_driver().ok_or(UNKNOWN_DRIVER)?;
        let preview = self.table_preview.as_ref().ok_or("No table is open.")?;
        plan_analyze(
            &preview
                .properties
                .design_target(driver)
                .ok_or("The table is not loaded.")?,
        )
    }

    fn run_table_design(&mut self, plan: DesignPlan, analyze: bool) -> Result<(), String> {
        let request_id = self.bridge.next_request_id();
        self.bridge
            .send(UiCommand::ApplyTableDesign {
                request_id,
                connection_id: self.connection.id.clone(),
                plan,
            })
            .map_err(|_| CHANNEL_CLOSED.to_owned())?;
        if let Some(state) = self.properties_mut() {
            state.run = Some(Run { request_id, analyze });
        }
        Ok(())
    }
}
