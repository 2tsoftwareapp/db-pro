//! App-wide saved tasks. Tasks name a connection, so one store serves every workspace.
//! Tasks run by hand; this build has no scheduler.

use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use db_pro_core::domain::saved_task::{
    SavedTask, SavedTaskPayload, SavedTaskRun, SavedTaskRunStatus, SavedTaskRunTrigger, SavedTaskStore,
};
use db_pro_protocol::{RequestId, TaskBridgeSender, UiConnectionSummary, UiEvent, UiQueryExecutionOutput};
use gpui_kit::Context;
use uuid::Uuid;

mod export;
mod plan;
mod storage;
mod view;

pub(crate) use view::TasksPanel;

struct PendingRun {
    task_id: Uuid,
    connection_id: String,
    started_at: DateTime<Utc>,
    export: Option<(PathBuf, &'static str)>,
}

pub(crate) struct SavedTasks {
    bridge: TaskBridgeSender,
    store: SavedTaskStore,
    /// `None` until loaded, or when loading failed: nothing may be written then.
    path: Option<PathBuf>,
    pending: HashMap<RequestId, PendingRun>,
    error: Option<String>,
    /// Finished runs not yet announced: succeeded, and the line to show.
    announcements: Vec<(bool, String)>,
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
            error: None,
            announcements: Vec::new(),
        }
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

    fn for_connection<'a>(&'a self, connection_id: &'a str) -> impl Iterator<Item = &'a SavedTask> {
        self.store
            .tasks
            .iter()
            .filter(move |task| task.connection_id == connection_id)
    }

    fn is_running(&self, task_id: Uuid) -> bool {
        self.pending.values().any(|run| run.task_id == task_id)
    }

    pub(crate) fn is_running_on(&self, connection_id: &str) -> bool {
        self.pending.values().any(|run| run.connection_id == connection_id)
    }

    /// Applies `change` to a copy and keeps it only once it is on disk.
    fn commit(&mut self, change: impl FnOnce(&mut SavedTaskStore) -> Result<(), String>) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        let mut next = self.store.clone();
        match change(&mut next).and_then(|()| storage::save(path, &next)) {
            Ok(()) => {
                self.store = next;
                self.error = None;
                true
            }
            Err(error) => {
                self.error = Some(error);
                false
            }
        }
    }

    fn create(&mut self, connection_id: &str, name: &str, sql: &str, cx: &mut Context<Self>) -> bool {
        let now = Utc::now();
        let task = SavedTask {
            id: Uuid::new_v4(),
            name: name.trim().to_owned(),
            description: String::new(),
            connection_id: connection_id.to_owned(),
            payload: SavedTaskPayload::Sql { sql: sql.to_owned() },
            created_at: now,
            updated_at: now,
            last_run: None,
            schedule: None,
        };
        let saved = if sql.trim().is_empty() {
            self.error = Some("Write some SQL in the query editor first.".to_owned());
            false
        } else {
            self.commit(|store| store.upsert(task))
        };
        cx.notify();
        saved
    }

    fn delete(&mut self, task_id: Uuid, cx: &mut Context<Self>) {
        if !self.is_running(task_id) {
            self.commit(|store| {
                store.remove(&task_id);
                Ok(())
            });
        }
        cx.notify();
    }

    /// Runs on the task's own connection, outside every editor tab and its transaction.
    fn run(&mut self, task_id: Uuid, connection: &UiConnectionSummary, cx: &mut Context<Self>) {
        let Some(task) = self.store.tasks.iter().find(|task| task.id == task_id) else {
            return;
        };
        if self.is_running(task_id) || task.connection_id != connection.id {
            return;
        }
        let Ok(action) = plan::plan(task, connection) else {
            return;
        };
        let export = self
            .path
            .as_deref()
            .and_then(std::path::Path::parent)
            .and_then(|data_dir| action.export_target(data_dir, task_id));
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
                    task_id,
                    connection_id: connection.id.clone(),
                    started_at: Utc::now(),
                    export,
                },
            );
        } else {
            self.error = Some("Runtime command channel is closed".to_owned());
        }
        cx.notify();
    }

    fn finish(&mut self, request_id: RequestId, result: Result<String, String>) -> bool {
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
            trigger: SavedTaskRunTrigger::Manual,
        };
        self.commit(|store| {
            store.record_run(record);
            Ok(())
        });
        true
    }

    pub(crate) fn on_event(&mut self, event: &UiEvent, cx: &mut Context<Self>) -> bool {
        let handled = match event {
            UiEvent::QueryMultiCompleted { request_id, output } => {
                let export = self.pending.get(request_id).and_then(|run| run.export.as_ref());
                let result = match export {
                    Some((path, format)) => export::write(path, format, output),
                    None => outcome(output),
                };
                self.finish(*request_id, result)
            }
            UiEvent::BackupCompleted {
                request_id,
                output_path,
                size_bytes,
            } => self.finish(
                *request_id,
                Ok(format!("Backup written to {output_path} ({size_bytes} bytes)")),
            ),
            UiEvent::MonitoringActionCompleted {
                request_id, succeeded, ..
            } => self.finish(
                *request_id,
                if *succeeded {
                    Ok("Maintenance completed.".to_owned())
                } else {
                    Err("Maintenance did not complete.".to_owned())
                },
            ),
            UiEvent::QueryFailed { request_id, message }
            | UiEvent::QueryFailedDetailed {
                request_id, message, ..
            } => self.finish(*request_id, Err(message.clone())),
            UiEvent::QueryCancelled { request_id } => self.finish(*request_id, Err("Cancelled".to_owned())),
            _ => false,
        };
        if handled {
            cx.notify();
        }
        handled
    }
}

#[cfg(test)]
#[path = "saved_tasks/tests/saved_tasks_tests.rs"]
mod tests;
