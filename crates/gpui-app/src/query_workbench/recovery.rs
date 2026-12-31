//! State and plumbing for screen 10: a failed manual transaction, and a
//! connection that was lost mid-statement.
//!
//! The ledger is per tab (each tab owns its own manual transaction). A lost
//! session is connection-wide, because `Reconnect` replaces the one handle
//! every tab's session_id is pinned to.

pub(super) mod ledger;
mod view;

use db_pro_core::domain::connection::DriverType;
use db_pro_core::domain::transaction_control::SessionTransaction;
use db_pro_core::domain::write_target::parse_write_target;
use db_pro_protocol::{RequestId, UiCommand, UiEvent};

pub(super) use ledger::{StepOutcome, TransactionLedger};
pub(in crate::query_workbench) use view::{render_recovery_banner, render_rollback_dialog};

use super::query_failure::ReportedError;
use super::table_tabs::TableTabKey;
use super::{driver_type, QueryWorkbench};

pub(super) fn shows_failed_transaction_banner(transaction_failed: bool, session_lost: bool) -> bool {
    transaction_failed && !session_lost
}

/// Why the connection stopped answering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LostKind {
    /// The statement in flight never reached the server, or reached it but the
    /// server's acknowledgement never came back; nothing is known to have run.
    Dropped,
    /// A commit was in flight when the session ended; the write may have landed.
    InFlight,
    /// The app closed the session because nobody used it. Nothing was in flight.
    Idle,
}

/// A row this write targeted, to re-fetch after reconnecting.
#[derive(Debug, Clone)]
pub(crate) struct VerifyTarget {
    pub(crate) schema: String,
    pub(crate) table: String,
    pub(crate) row_key: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub(crate) struct LostSession {
    pub(crate) kind: LostKind,
    pub(crate) message: String,
    pub(crate) reconnect_request: Option<RequestId>,
    pub(crate) reconnect_error: Option<String>,
    /// The write that was interrupted, when one row can be identified.
    pub(crate) verify: Option<VerifyTarget>,
    /// Set once the user has looked and moved on.
    pub(crate) verified: bool,
    /// A new session now backs the connection; still true after it is verified,
    /// until the banner is dismissed.
    pub(crate) reconnected: bool,
}

impl QueryWorkbench {
    /// A run must not start while a tab's transaction has failed, or the
    /// connection has no verified outcome yet.
    pub(super) fn recovery_run_blocker(&self) -> Option<&'static str> {
        if let Some(lost) = self.session_lost.as_ref() {
            if lost.kind == LostKind::Idle {
                return Some("Reconnect before running more statements.");
            }
            if !lost.verified {
                return Some(if lost.reconnect_request.is_some() {
                    "Reconnecting — wait for the new session before running more statements."
                } else {
                    "Reconnect, and verify the outcome, before running more statements."
                });
            }
        }
        if self.active_tab().tx_ledger.has_failed() {
            return Some("Roll back the failed transaction before running more statements.");
        }
        None
    }

    pub(super) fn open_rollback_review(&mut self) {
        self.active_tab_mut().rollback_review_open = true;
    }

    pub(super) fn close_rollback_review(&mut self) {
        self.active_tab_mut().rollback_review_open = false;
    }

    pub(super) fn confirm_rollback_review(&mut self) {
        self.active_tab_mut().rollback_review_open = false;
        self.run_transaction_control("ROLLBACK");
    }

    pub(super) fn reconnect_connection(&mut self) {
        let Some(lost) = &mut self.session_lost else {
            return;
        };
        if lost.reconnect_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::Reconnect {
            request_id,
            connection_id: self.connection.id.clone(),
        };
        if self.bridge.send(command).is_ok() {
            lost.reconnect_request = Some(request_id);
            lost.reconnect_error = None;
        } else {
            lost.reconnect_error = Some("Runtime command channel is closed".to_owned());
        }
    }

    /// The shell closed this connection's session after `minutes` without use.
    pub(crate) fn note_idle_disconnect(&mut self, minutes: u64) {
        self.session_lost = Some(LostSession {
            kind: LostKind::Idle,
            message: format!("No activity for {minutes} minutes."),
            reconnect_request: None,
            reconnect_error: None,
            verify: None,
            verified: false,
            reconnected: false,
        });
    }

    pub(crate) fn is_idle_disconnected(&self) -> bool {
        self.session_lost
            .as_ref()
            .is_some_and(|lost| lost.kind == LostKind::Idle)
    }

    pub(super) fn dismiss_session_lost(&mut self) {
        self.session_lost = None;
    }

    pub(super) fn mark_outcome_verified(&mut self) {
        if let Some(lost) = &mut self.session_lost {
            lost.verified = true;
        }
    }

    /// Opens the row the interrupted write targeted, so the user can compare it
    /// with what the draft meant to send.
    pub(super) fn verify_lost_row(&mut self, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) {
        let Some(target) = self.session_lost.as_ref().and_then(|lost| lost.verify.clone()) else {
            return;
        };
        let filter = target
            .row_key
            .iter()
            .map(|(column, value)| {
                format!(
                    "{} = {}",
                    super::row_filter::column_text(column),
                    super::row_filter::text_literal(value)
                )
            })
            .collect::<Vec<_>>()
            .join(" AND ");
        let key: TableTabKey = (target.schema, target.table);
        self.open_table_rows(key, Some(&filter), window, cx);
    }

    pub(super) fn on_recovery_event(&mut self, event: &UiEvent) -> bool {
        match event {
            UiEvent::SessionTransaction { request_id, state } => self.on_session_transaction(*request_id, *state),
            UiEvent::Reconnected { request_id, .. } => self.on_reconnected(*request_id),
            UiEvent::ReconnectFailed { request_id, message } => self.on_reconnect_failed(*request_id, message),
            _ => false,
        }
    }

    fn on_session_transaction(&mut self, request_id: RequestId, state: SessionTransaction) -> bool {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.running_request == Some(request_id)) else {
            return false;
        };
        match state {
            SessionTransaction::Failed => tab.tx_ledger.mark_failed(true),
            SessionTransaction::NotOpen => tab.tx_ledger.clear(),
            SessionTransaction::Open | SessionTransaction::Unknown => {}
        }
        true
    }

    fn on_reconnected(&mut self, request_id: RequestId) -> bool {
        let is_ours = self
            .session_lost
            .as_ref()
            .is_some_and(|lost| lost.reconnect_request == Some(request_id));
        if !is_ours {
            return false;
        }
        if self.is_idle_disconnected() {
            self.session_lost = None;
            self.push_toast(
                crate::app::notifications::FeedbackLevel::Success,
                "Reconnected",
                "New session.",
            );
            return true;
        }
        if let Some(lost) = &mut self.session_lost {
            lost.reconnect_request = None;
            lost.reconnect_error = None;
            lost.reconnected = true;
        }
        for tab in &mut self.tabs {
            tab.in_transaction = false;
            tab.pending_transaction = None;
            tab.tx_ledger.clear();
        }
        self.push_toast(
            crate::app::notifications::FeedbackLevel::Success,
            "Reconnected",
            "New session · No auto-replay. Verify any write that was in flight.",
        );
        true
    }

    /// `Disconnected` before a new session exists, `New session` once it does
    /// but the interrupted write still needs a look.
    pub(crate) fn session_lost_label(&self) -> Option<&'static str> {
        lost_session_label(self.session_lost.as_ref())
    }

    fn on_reconnect_failed(&mut self, request_id: RequestId, message: &str) -> bool {
        let Some(lost) = &mut self.session_lost else {
            return false;
        };
        if lost.reconnect_request != Some(request_id) {
            return false;
        }
        lost.reconnect_request = None;
        lost.reconnect_error = Some(message.to_owned());
        true
    }

    /// Seeds a failed manual transaction for a deterministic screenshot, bypassing
    /// a real duplicate-key error against a live connection.
    pub(crate) fn seed_capture_failed_transaction(&mut self) {
        let driver = DriverType::SQLite;
        let tab = self.active_tab_mut();
        tab.in_transaction = true;
        tab.tx_ledger
            .record("BEGIN", StepOutcome::Applied { affected: None }, false, driver);
        tab.tx_ledger.record(
            "UPDATE orders SET status = 'shipped' WHERE id = 104",
            StepOutcome::Applied { affected: Some(1) },
            true,
            driver,
        );
        tab.tx_ledger.record(
            "UPDATE orders SET total_cents = total_cents - 500 WHERE id = 999",
            StepOutcome::Failed {
                reference: "23503".to_owned(),
            },
            true,
            driver,
        );
        tab.tx_ledger.mark_failed(true);
    }

    /// Seeds the failed transaction above and opens its rollback review dialog,
    /// for a deterministic screenshot.
    pub(crate) fn seed_capture_rollback_review(&mut self) {
        self.seed_capture_failed_transaction();
        self.active_tab_mut().rollback_review_open = true;
    }

    /// Seeds a lost-session banner for a deterministic screenshot, bypassing a
    /// real dropped connection.
    pub(crate) fn seed_capture_lost_session(&mut self, reconnected: bool) {
        self.session_lost = Some(LostSession {
            kind: LostKind::Dropped,
            message: "connection closed while a statement was in flight".to_owned(),
            reconnect_request: None,
            reconnect_error: None,
            verify: Some(VerifyTarget {
                schema: "main".to_owned(),
                table: "orders".to_owned(),
                row_key: vec![("id".to_owned(), "104".to_owned())],
            }),
            verified: false,
            reconnected,
        });
    }

    /// Enters the lost-session state from a failed run, when the error names it.
    pub(super) fn note_session_loss(&mut self, error: &ReportedError, sql: &str) {
        let Some(kind) = classify_lost_kind(&error.code) else {
            return;
        };
        let verify = driver_type(&self.connection.driver).and_then(|driver| {
            let summary = self.active_tab().query_schema.summary.as_ref()?;
            verify_target_for(sql, driver, summary)
        });
        self.session_lost = Some(LostSession {
            kind,
            message: error.message.clone(),
            reconnect_request: None,
            reconnect_error: None,
            verify,
            verified: false,
            reconnected: false,
        });
    }
}

/// `Disconnected` before a new session exists, `New session` once it does but
/// unverified, `None` once the outcome is settled or there is nothing to show.
fn lost_session_label(lost: Option<&LostSession>) -> Option<&'static str> {
    let lost = lost?;
    if lost.verified {
        return None;
    }
    Some(if lost.reconnected {
        "New session"
    } else {
        "Disconnected"
    })
}

/// How a provider error code names the connection as lost, when it does.
fn classify_lost_kind(code: &str) -> Option<LostKind> {
    if code == db_pro_core::domain::error::CONNECTION_LOST_IN_FLIGHT_CODE || code == "TRANSACTION_FINAL_OUTCOME_UNKNOWN"
    {
        Some(LostKind::InFlight)
    } else if code == db_pro_core::domain::error::CONNECTION_LOST_CODE {
        Some(LostKind::Dropped)
    } else {
        None
    }
}

/// Guesses the one row `sql` wrote, from the connection's cached schema summary.
fn verify_target_for(
    sql: &str,
    driver: DriverType,
    summary: &db_pro_protocol::UiSchemaSummary,
) -> Option<VerifyTarget> {
    let target = parse_write_target(sql, driver)?;
    if target.may_keep_existing_row {
        return None;
    }
    let table_name = target.table.clone();
    let schema_name = target.schema.clone();
    let table_info = summary.table_details.iter().find(|item| {
        item.name.eq_ignore_ascii_case(&table_name)
            && schema_name
                .as_deref()
                .is_none_or(|schema| item.schema.eq_ignore_ascii_case(schema))
    })?;
    let primary_key: Vec<String> = table_info
        .columns
        .iter()
        .filter(|column| column.is_primary_key)
        .map(|column| column.name.clone())
        .collect();
    let row_key = target.row_key(&primary_key)?;
    Some(VerifyTarget {
        schema: table_info.schema.clone(),
        table: table_info.name.clone(),
        row_key,
    })
}

#[cfg(test)]
#[path = "tests/recovery_tests.rs"]
mod tests;
