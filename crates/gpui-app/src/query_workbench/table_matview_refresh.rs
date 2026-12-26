//! Refresh for `TablePreviewMode::Refresh` (materialized views only).
//!
//! PostgreSQL exposes no cancel for `REFRESH MATERIALIZED VIEW` short of
//! terminating the backend running it (the Sessions & Locks screen, not yet
//! built), and no native percent-progress — this tab shows an indeterminate
//! "running" state rather than inventing either.

use db_pro_core::domain::view_plan::{plan_refresh_materialized_view, RefreshMaterializedViewPlanRequest};
use db_pro_protocol::{RequestId, UiCommand, UiEvent, UiTableIndex};
use gpui_kit::{Context, Window};

use super::QueryWorkbench;
use crate::app::notifications::FeedbackLevel;

#[derive(Default)]
pub(super) struct MatviewRefresh {
    pub(super) concurrently: bool,
    pub(super) request: Option<RequestId>,
    pub(super) error: Option<String>,
    pub(super) last_refreshed_at: Option<std::time::Instant>,
}

/// A column-only, non-partial `UNIQUE` index — what PostgreSQL requires for
/// `REFRESH MATERIALIZED VIEW CONCURRENTLY`. Expression indexes still pass
/// this check because `UiTableIndex` does not say whether `columns` came from
/// plain columns or an expression; a real expression-based unique index is
/// rare enough on a materialized view that this is a documented
/// simplification, not a silent one — PostgreSQL itself rejects the
/// statement if the check is wrong, it is never applied blind.
pub(super) fn has_qualifying_unique_index(indexes: &[UiTableIndex]) -> bool {
    indexes.iter().any(|index| index.unique && index.predicate.is_none())
}

impl QueryWorkbench {
    pub(super) fn ensure_matview_refresh(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        if preview.matview_refresh.is_none() {
            preview.matview_refresh = Some(MatviewRefresh::default());
        }
    }

    pub(super) fn set_matview_refresh_concurrently(&mut self, concurrently: bool) {
        if let Some(preview) = &mut self.table_preview {
            if let Some(refresh) = &mut preview.matview_refresh {
                refresh.concurrently = concurrently;
            }
        }
    }

    pub(super) fn start_matview_refresh(&mut self) {
        if self.connection.readonly {
            return;
        }
        let Some(preview) = &self.table_preview else {
            return;
        };
        let Some(refresh) = &preview.matview_refresh else {
            return;
        };
        if refresh.request.is_some() {
            return;
        }
        let plan = plan_refresh_materialized_view(RefreshMaterializedViewPlanRequest {
            schema: &preview.schema,
            name: &preview.table,
            concurrently: refresh.concurrently,
            driver: &self.connection.driver,
        });
        let sql = match plan {
            Ok(sql) => sql,
            Err(error) => {
                if let Some(preview) = &mut self.table_preview {
                    if let Some(refresh) = &mut preview.matview_refresh {
                        refresh.error = Some(error);
                    }
                }
                return;
            }
        };
        let request_id = self.bridge.next_request_id();
        let sent = self
            .bridge
            .send(UiCommand::ExecuteDdl {
                request_id,
                connection_id: self.connection.id.clone(),
                sql,
            })
            .is_ok();
        let Some(preview) = &mut self.table_preview else {
            return;
        };
        let Some(refresh) = &mut preview.matview_refresh else {
            return;
        };
        if sent {
            refresh.request = Some(request_id);
            refresh.error = None;
        } else {
            refresh.error = Some("Runtime command channel is closed".to_owned());
        }
    }

    pub(super) fn on_matview_refresh_event(&mut self, event: &UiEvent) -> bool {
        let Some(request_id) = self
            .table_preview
            .as_ref()
            .and_then(|preview| preview.matview_refresh.as_ref())
            .and_then(|refresh| refresh.request)
        else {
            return false;
        };
        let subject = self
            .table_preview
            .as_ref()
            .map(|preview| format!("{}.{}", preview.schema, preview.table))
            .unwrap_or_default();
        match event {
            UiEvent::DdlCompleted { request_id: id, .. } if *id == request_id => {
                if let Some(preview) = &mut self.table_preview {
                    if let Some(refresh) = &mut preview.matview_refresh {
                        refresh.request = None;
                        refresh.error = None;
                        refresh.last_refreshed_at = Some(std::time::Instant::now());
                    }
                }
                self.push_toast(FeedbackLevel::Success, "Refreshed", format!("Refreshed {subject}."));
                // Row counts and index catalogs may have changed; `table_info` stays
                // populated with the pre-refresh snapshot until a fresh LoadTableInfo
                // response actually arrives, so request one instead of just clearing
                // the in-flight request id (which triggered no reload at all).
                self.reload_table_preview();
                true
            }
            UiEvent::QueryFailed {
                request_id: id,
                message,
            } if *id == request_id => {
                if let Some(preview) = &mut self.table_preview {
                    if let Some(refresh) = &mut preview.matview_refresh {
                        refresh.request = None;
                        refresh.error = Some(message.clone());
                    }
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "tests/table_matview_refresh_tests.rs"]
mod tests;
