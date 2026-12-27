//! App-wide saved tasks: shared store, in-app scheduler, and run history.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use chrono::{DateTime, Utc};
use db_pro_core::domain::saved_task::{
    SavedTask, SavedTaskRun, SavedTaskRunStatus, SavedTaskRunTrigger, SavedTaskStore,
};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiCommand, UiConnectionSummary, UiEvent, UiQueryExecutionOutput};
use gpui_kit::Context;
use uuid::Uuid;

mod editor_view;
mod export;
mod plan;
pub(crate) mod scheduler;
mod storage;
mod view;

pub(crate) use view::TasksPanel;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ScheduleOptions {
    pub(crate) interval_minutes: u64,
    pub(crate) allow_destructive: bool,
}

struct PendingRun {
    task_id: Uuid,
    connection_id: String,
    started_at: DateTime<Utc>,
    trigger: SavedTaskRunTrigger,
    export: Option<(PathBuf, &'static str)>,
}

pub(crate) struct SavedTasks {
    bridge: TaskBridgeSender,
    store: SavedTaskStore,
    /// `None` until loaded, or when loading failed: nothing may be written then.
    path: Option<PathBuf>,
    pending: HashMap<RequestId, PendingRun>,
    connections: Vec<UiConnectionSummary>,
    connections_loaded: bool,
    connections_request: Option<RequestId>,
    error: Option<String>,
    /// Finished runs not yet announced: succeeded, and the line to show.
    announcements: Vec<(bool, String)>,
    transaction_blocked_connections: HashSet<String>,
}

fn outcome(output: &UiQueryExecutionOutput) -> Result<String, String> {
    if let Some(error) = output.statements.iter().find_map(|statement| statement.error.as_ref()) {
        return Err(error.message.clone());
    }
    let rows: u64 = output
        .statements
        .iter()
        .filter_map(|statement| statement.result_set.as_ref())
        .map(|result| result.row_count)
        .sum();
    Ok(format!(
        "{} statement(s) finished · {rows} row(s) returned",
        output.statements.len()
    ))
}

impl SavedTasks {
    pub(crate) fn new(bridge: TaskBridgeSender) -> Self {
        Self {
            bridge,
            store: SavedTaskStore::new(),
            path: None,
            pending: HashMap::new(),
            connections: Vec::new(),
            connections_loaded: false,
            connections_request: None,
            error: None,
            announcements: Vec::new(),
            transaction_blocked_connections: HashSet::new(),
        }
    }

    pub(crate) fn set_blocked_connections(&mut self, blocked: HashSet<String>) {
        self.transaction_blocked_connections = blocked;
    }

    pub(crate) fn is_connection_in_transaction(&self, connection_id: &str) -> bool {
        self.transaction_blocked_connections.contains(connection_id)
    }

    pub(crate) fn take_announcements(&mut self) -> Vec<(bool, String)> {
        std::mem::take(&mut self.announcements)
    }

    pub(crate) fn load(&mut self, data_dir: &std::path::Path) {
        match storage::load(data_dir, crate::legacy_diagram_layout::legacy_storage_file().as_deref()) {
            Ok((store, path)) => {
                self.store = store;
                self.path = Some(path);
                self.error = None;
            }
            Err(error) => self.error = Some(format!("Saved tasks are read-only: {error}")),
        }
    }

    pub(crate) fn request_connections(&mut self) {
        if self.connections_request.is_some() {
            return;
        }
        let request_id = self.bridge.next_request_id();
        if self.bridge.send(UiCommand::ListConnections { request_id }).is_ok() {
            self.connections_request = Some(request_id);
        }
    }

    pub(crate) fn connections(&self) -> &[UiConnectionSummary] {
        &self.connections
    }

    pub(crate) fn connections_loaded(&self) -> bool {
        self.connections_loaded
    }

    pub(crate) fn store(&self) -> &SavedTaskStore {
        &self.store
    }

    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(crate) fn is_running(&self, task_id: Uuid) -> bool {
        self.pending.values().any(|run| run.task_id == task_id)
    }

    pub(crate) fn has_running_tasks(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(crate) fn is_running_on(&self, connection_id: &str) -> bool {
        self.pending.values().any(|run| run.connection_id == connection_id)
    }

    pub(crate) fn is_orphaned(&self, task: &SavedTask) -> bool {
        self.connections_loaded
            && !self
                .connections
                .iter()
                .any(|connection| connection.id == task.connection_id)
    }

    pub(crate) fn connection_summary(&self, connection_id: &str) -> Option<&UiConnectionSummary> {
        self.connections
            .iter()
            .find(|connection| connection.id == connection_id)
    }

    /// Applies `change` to a copy and keeps it only once it is on disk.
    fn commit_result(&mut self, change: impl FnOnce(&mut SavedTaskStore) -> Result<(), String>) -> Result<(), String> {
        let mut next = self.store.clone();
        change(&mut next)?;
        if let Some(path) = &self.path {
            storage::save(path, &next)?;
        } else {
            return Err("Saved tasks storage is not loaded.".to_owned());
        }
        self.store = next;
        self.error = None;
        Ok(())
    }

    fn commit(&mut self, change: impl FnOnce(&mut SavedTaskStore) -> Result<(), String>) -> bool {
        match self.commit_result(change) {
            Ok(()) => true,
            Err(error) => {
                self.error = Some(error);
                false
            }
        }
    }

    pub(crate) fn upsert_task(&mut self, task: SavedTask, cx: &mut Context<Self>) -> Result<(), String> {
        let result = self.commit_result(|store| store.upsert(task));
        if let Err(error) = &result {
            self.error = Some(error.clone());
        }
        cx.notify();
        result
    }

    pub(crate) fn reassign_task(
        &mut self,
        task_id: Uuid,
        connection_id: String,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(mut task) = self.store.tasks.iter().find(|task| task.id == task_id).cloned() else {
            return Err("Saved task not found.".to_owned());
        };
        task.connection_id = connection_id;
        task.updated_at = Utc::now();
        self.upsert_task(task, cx)
    }

    pub(crate) fn delete(&mut self, task_id: Uuid, cx: &mut Context<Self>) {
        if !self.is_running(task_id) {
            self.commit(|store| {
                store.remove(&task_id);
                Ok(())
            });
        }
        cx.notify();
    }

    pub(crate) fn enable_schedule(
        &mut self,
        task_id: Uuid,
        interval_minutes: u64,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let allow_destructive = self
            .store
            .tasks
            .iter()
            .find(|task| task.id == task_id)
            .and_then(|task| task.schedule.as_ref())
            .is_some_and(|schedule| schedule.allow_destructive);
        self.enable_schedule_with_policy(
            task_id,
            ScheduleOptions {
                interval_minutes,
                allow_destructive,
            },
            cx,
        )
    }

    pub(crate) fn enable_schedule_with_policy(
        &mut self,
        task_id: Uuid,
        options: ScheduleOptions,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let now = Utc::now();
        let result = self.commit_result(|store| {
            scheduler::enable_schedule(store, task_id, options.interval_minutes, options.allow_destructive, now)
        });
        if let Err(error) = &result {
            self.error = Some(error.clone());
        }
        cx.notify();
        result
    }

    pub(crate) fn disable_schedule(&mut self, task_id: Uuid, cx: &mut Context<Self>) -> Result<(), String> {
        let result = self.commit_result(|store| scheduler::disable_schedule(store, task_id));
        if let Err(error) = &result {
            self.error = Some(error.clone());
        }
        cx.notify();
        result
    }

    pub(crate) fn next_scheduler_delay(&self, now: DateTime<Utc>) -> Duration {
        scheduler::next_scheduler_delay(&self.store, !self.pending.is_empty(), now)
    }

    pub(crate) fn take_due_tasks(&mut self, now: DateTime<Utc>) -> Vec<SavedTask> {
        let Some(path) = self.path.clone() else {
            return Vec::new();
        };
        let mut next = self.store.clone();
        let due = scheduler::take_due_tasks(&mut next, now);
        if due.is_empty() {
            return due;
        }
        if let Err(error) = storage::save(&path, &next) {
            self.error = Some(error);
            return Vec::new();
        }
        self.store = next;
        due
    }

    /// Runs all currently due scheduled tasks whose connections are available and not in an open transaction.
    pub(crate) fn run_due_tasks(
        &mut self,
        now: DateTime<Utc>,
        blocked_connections: &[String],
        cx: &mut Context<Self>,
    ) -> usize {
        let due = self.take_due_tasks(now);
        let mut started = 0;
        for task in due {
            if self.run_scheduled_task(&task, blocked_connections, cx) {
                started += 1;
            }
        }
        started
    }

    pub(crate) fn run_scheduled_task(
        &mut self,
        task: &SavedTask,
        blocked_connections: &[String],
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_running(task.id) {
            return false;
        }
        let trigger = scheduler::trigger_for_task(task);
        if blocked_connections.iter().any(|id| id == &task.connection_id) {
            self.record_immediate_outcome(
                task,
                trigger,
                Err("Skipped scheduled run: query editor holds an open transaction.".to_owned()),
            );
            cx.notify();
            return false;
        }
        if task.payload.is_destructive()
            && !task
                .schedule
                .as_ref()
                .is_some_and(|schedule| schedule.allow_destructive)
        {
            self.record_immediate_outcome(
                task,
                trigger,
                Err("Scheduled destructive task blocked by policy.".to_owned()),
            );
            cx.notify();
            return false;
        }
        let Some(connection) = self.connection_summary(&task.connection_id).cloned() else {
            self.record_immediate_outcome(
                task,
                trigger,
                Err("Connection for scheduled task no longer exists.".to_owned()),
            );
            cx.notify();
            return false;
        };
        let dispatched = self.dispatch_task(task, &connection, trigger);
        cx.notify();
        dispatched
    }

    /// Runs on the task's own connection, outside every editor tab and its transaction.
    pub(crate) fn run_task(&mut self, task_id: Uuid, connection: &UiConnectionSummary, cx: &mut Context<Self>) {
        let Some(task) = self.store.tasks.iter().find(|task| task.id == task_id).cloned() else {
            return;
        };
        self.dispatch_task(&task, connection, SavedTaskRunTrigger::Manual);
        cx.notify();
    }

    fn dispatch_task(
        &mut self,
        task: &SavedTask,
        connection: &UiConnectionSummary,
        trigger: SavedTaskRunTrigger,
    ) -> bool {
        if self.is_running(task.id) || task.connection_id != connection.id {
            return false;
        }
        let action = match plan::plan(task, connection) {
            Ok(action) => action,
            Err(reason) => {
                self.record_immediate_outcome(task, trigger, Err(reason));
                return false;
            }
        };
        let export = self
            .path
            .as_deref()
            .and_then(std::path::Path::parent)
            .and_then(|data_dir| action.export_target(data_dir, task.id));
        let request_id = self.bridge.next_request_id();
        if self
            .bridge
            .send(action.command(request_id, connection.id.clone()))
            .is_ok()
        {
            self.error = None;
            self.pending.insert(
                request_id,
                PendingRun {
                    task_id: task.id,
                    connection_id: connection.id.clone(),
                    started_at: Utc::now(),
                    trigger,
                    export,
                },
            );
            true
        } else {
            self.error = Some("Runtime command channel is closed".to_owned());
            false
        }
    }

    fn record_immediate_outcome(
        &mut self,
        task: &SavedTask,
        trigger: SavedTaskRunTrigger,
        result: Result<String, String>,
    ) {
        let now = Utc::now();
        let (status, message) = match result {
            Ok(message) => (SavedTaskRunStatus::Success, message),
            Err(message) => (SavedTaskRunStatus::Failed, message),
        };
        self.announcements.push((
            status == SavedTaskRunStatus::Success,
            format!("{}: {message}", task.name),
        ));
        let record = SavedTaskRun {
            id: Uuid::new_v4(),
            task_id: task.id,
            status,
            started_at: now,
            finished_at: now,
            duration_ms: 0,
            message,
            trigger,
        };
        self.commit(|store| {
            store.record_run(record);
            Ok(())
        });
    }

    pub(crate) fn on_task_finished(&mut self, request_id: RequestId, result: Result<String, String>) -> bool {
        let Some(run) = self.pending.remove(&request_id) else {
            return false;
        };
        let finished_at = Utc::now();
        let (status, message) = match result {
            Ok(message) => (SavedTaskRunStatus::Success, message),
            Err(message) => (SavedTaskRunStatus::Failed, message),
        };
        let name = self
            .store
            .tasks
            .iter()
            .find(|task| task.id == run.task_id)
            .map_or_else(|| "Saved task".to_owned(), |task| task.name.clone());
        self.announcements
            .push((status == SavedTaskRunStatus::Success, format!("{name}: {message}")));
        let record = SavedTaskRun {
            id: Uuid::new_v4(),
            task_id: run.task_id,
            status,
            started_at: run.started_at,
            finished_at,
            duration_ms: (finished_at - run.started_at).num_milliseconds().max(0) as u64,
            message,
            trigger: run.trigger,
        };
        self.commit(|store| {
            store.record_run(record);
            Ok(())
        });
        true
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::ConnectionsLoaded {
                request_id,
                connections,
            } => {
                if self.connections_request == Some(*request_id) {
                    self.connections_request = None;
                }
                let changed = !self.connections_loaded || self.connections != *connections;
                self.connections = connections.clone();
                self.connections_loaded = true;
                changed
            }
            UiEvent::QueryMultiCompleted { request_id, output } => self.complete_query(*request_id, output),
            UiEvent::QueryCompleted { request_id, result, .. } => self.on_task_finished(
                *request_id,
                Ok(format!(
                    "1 statement(s) finished · {} row(s) returned",
                    result.row_count
                )),
            ),
            UiEvent::BackupCompleted {
                request_id,
                output_path,
                size_bytes,
            } => self.on_task_finished(
                *request_id,
                Ok(format!("Backup written to {output_path} ({size_bytes} bytes)")),
            ),
            UiEvent::MonitoringActionCompleted {
                request_id, succeeded, ..
            } => self.on_task_finished(
                *request_id,
                if *succeeded {
                    Ok("Maintenance completed.".to_owned())
                } else {
                    Err("Maintenance did not complete.".to_owned())
                },
            ),
            UiEvent::QueryFailed { request_id, message } => self.fail_request(*request_id, message),
            UiEvent::QueryFailedDetailed {
                request_id, message, ..
            } => self.on_task_finished(*request_id, Err(message.clone())),
            UiEvent::QueryCancelled { request_id } => self.on_task_finished(*request_id, Err("Cancelled".to_owned())),
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }

    fn complete_query(&mut self, request_id: RequestId, output: &UiQueryExecutionOutput) -> bool {
        let export = self.pending.get(&request_id).and_then(|run| run.export.as_ref());
        let result = match export {
            Some((path, format)) => export::write(path, format, output),
            None => outcome(output),
        };
        self.on_task_finished(request_id, result)
    }

    fn fail_request(&mut self, request_id: RequestId, message: &str) -> bool {
        if self.connections_request == Some(request_id) {
            self.connections_request = None;
            return true;
        }
        self.on_task_finished(request_id, Err(message.to_owned()))
    }
}

#[cfg(test)]
#[path = "saved_tasks/tests/saved_tasks_tests.rs"]
mod tests;
