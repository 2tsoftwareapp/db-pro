//! Closes database sessions and SSH tunnels nobody has used for a while.
//!
//! The workspace stays open with its tabs and drafts; only the server session goes away, and the
//! editor offers to reconnect.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use db_pro_protocol::{RequestId, UiCommand};
use gpui_kit::{App, Context};

use super::workspace::ConnectionWorkspace;
use super::MigrationShell;

/// How often idle connections are looked for.
const CHECK_EVERY: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IdleAction {
    Keep,
    Disconnect,
    /// Idle for long enough, but closing would throw away an uncommitted transaction.
    WarnOpenTransaction,
}

pub(super) fn idle_action(idle_for: Duration, timeout: Duration, in_transaction: bool, warned: bool) -> IdleAction {
    match (idle_for >= timeout, in_transaction, warned) {
        (false, ..) | (true, true, true) => IdleAction::Keep,
        (true, true, false) => IdleAction::WarnOpenTransaction,
        (true, false, _) => IdleAction::Disconnect,
    }
}

/// When a workspace was last used.
#[derive(Debug, Clone, Copy)]
pub(super) struct IdleClock {
    pub(super) last_used: Instant,
    /// The open-transaction warning was already shown for this idle period.
    pub(super) warned: bool,
}

impl IdleClock {
    pub(super) fn starting(now: Instant) -> Self {
        Self {
            last_used: now,
            warned: false,
        }
    }

    pub(super) fn used(&mut self, at: Instant) {
        if at > self.last_used {
            *self = Self::starting(at);
        }
    }
}

impl MigrationShell {
    pub(super) fn start_idle_reaper(&mut self, cx: &mut Context<Self>) {
        self.idle_reaper_task = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(CHECK_EVERY).await;
            if this
                .update(cx, |shell, cx| shell.reap_idle_connections(Instant::now(), cx))
                .is_err()
            {
                break;
            }
        }));
    }

    pub(super) fn reap_idle_connections(&mut self, now: Instant, cx: &mut Context<Self>) {
        let Some(timeout) = super::preferences::idle_disconnect_after(cx) else {
            return;
        };
        if self.hold_while_working(now, cx) {
            return;
        }
        let (close, warn) = self.sort_idle_workspaces(now, timeout, cx);
        let minutes = timeout.as_secs() / 60;
        for name in warn {
            self.feedback.notify_warning(
                "Open transaction on an idle connection",
                format!("{name} has been idle for {minutes} minutes and still holds locks. Commit or roll back."),
            );
            cx.notify();
        }
        for connection_id in close {
            self.disconnect_idle(connection_id, minutes, cx);
        }
    }

    /// Comparisons and copies reach into other connections, so running work anywhere holds every
    /// connection open.
    fn hold_while_working(&mut self, now: Instant, cx: &App) -> bool {
        let working: Vec<bool> = self.workspaces.iter().map(|ws| is_working(ws, cx)).collect();
        if !working.contains(&true) && !self.saved_tasks.read(cx).has_running_tasks() {
            return false;
        }
        for (workspace, working) in self.workspaces.iter_mut().zip(working) {
            if working {
                workspace.idle.used(now);
            }
        }
        true
    }

    /// Connections to close, and names of those an open transaction keeps open.
    fn sort_idle_workspaces(&mut self, now: Instant, timeout: Duration, cx: &App) -> (Vec<String>, Vec<String>) {
        let scheduled = self.scheduled_connections(cx);
        let (mut close, mut warn) = (Vec::new(), Vec::new());
        for workspace in &mut self.workspaces {
            if self.active_workspace_id.as_deref() == Some(workspace.connection.id.as_str()) {
                workspace.idle.used(self.last_input);
            }
            let query = workspace.query.read(cx);
            // MongoDB has no reconnect banner, and a schedule needs its connection to stay up.
            if workspace.mongodb.is_some()
                || query.session_lost_label().is_some()
                || scheduled.contains(&workspace.connection.id)
            {
                continue;
            }
            let idle_for = now.saturating_duration_since(workspace.idle.last_used);
            match idle_action(idle_for, timeout, query.holds_transaction(), workspace.idle.warned) {
                IdleAction::Keep => {}
                IdleAction::Disconnect => close.push(workspace.connection.id.clone()),
                IdleAction::WarnOpenTransaction => {
                    workspace.idle.warned = true;
                    warn.push(workspace.connection.name.clone());
                }
            }
        }
        (close, warn)
    }

    fn scheduled_connections(&self, cx: &App) -> HashSet<String> {
        let tasks = &self.saved_tasks.read(cx).store().tasks;
        tasks
            .iter()
            .filter(|task| task.schedule.is_some())
            .map(|task| task.connection_id.clone())
            .collect()
    }

    fn disconnect_idle(&mut self, connection_id: String, minutes: u64, cx: &mut Context<Self>) {
        let request_id = self.bridge.next_request_id();
        let command = UiCommand::Disconnect {
            request_id,
            connection_id: connection_id.clone(),
        };
        if self.bridge.send(command).is_err() {
            tracing::warn!(%connection_id, "could not close an idle connection: runtime is gone");
            return;
        }
        self.idle_disconnects.insert(request_id);
        if let Some(workspace) = self.workspaces.iter().find(|ws| ws.connection.id == connection_id) {
            workspace.query.update(cx, |query, cx| {
                query.note_idle_disconnect(minutes);
                cx.notify();
            });
            let name = workspace.connection.name.clone();
            self.feedback.notify_info(
                "Idle connection closed",
                format!("{name}: reconnect from the editor when you need it."),
            );
        }
        cx.notify();
    }

    /// Whether this event answers a disconnect the reaper asked for.
    pub(super) fn finish_idle_disconnect(&mut self, request_id: RequestId) -> bool {
        self.idle_disconnects.remove(&request_id)
    }
}

/// Work that uses a session right now. An open transaction is judged separately.
fn is_working(workspace: &ConnectionWorkspace, cx: &App) -> bool {
    workspace.query.read(cx).has_session_work()
        || workspace.agent.read(cx).is_busy()
        || workspace.data.read(cx).is_busy()
        || workspace.backup.read(cx).is_busy()
        || workspace.compare.read(cx).is_busy()
        || workspace.builder.read(cx).is_busy()
        || workspace.test_check.read(cx).is_busy()
        || workspace.objects.read(cx).is_busy()
        || workspace.monitoring.read(cx).mutation_busy()
        || workspace.security.read(cx).mutation_busy()
        || workspace.server.read(cx).mutation_busy()
}

#[cfg(test)]
#[path = "tests/idle_reaper_tests.rs"]
mod tests;
