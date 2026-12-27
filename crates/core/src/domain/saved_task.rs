//! Saved database tasks and run history (#206).
//!
//! Payloads reference connection IDs only — never embed secrets.

use crate::domain::query::parameter_binding::ParameterDefault;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedTaskKind {
    Sql,
    Export,
    Backup,
    Maintenance,
}

impl SavedTaskKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sql => "SQL",
            Self::Export => "Export",
            Self::Backup => "Backup",
            Self::Maintenance => "Maintenance",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SavedTaskPayload {
    Sql {
        sql: String,
        /// Values the task binds to the placeholders in `sql` each time it runs.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        parameters: Vec<ParameterDefault>,
    },
    Export {
        /// Qualified table name or empty for active query export.
        table: Option<String>,
        format: String,
    },
    Backup {
        output_path: String,
        custom_format: bool,
    },
    Maintenance {
        /// Provider-aware maintenance verb, e.g. `vacuum`, `analyze`.
        operation: String,
        target: Option<String>,
    },
}

impl SavedTaskPayload {
    pub fn kind(&self) -> SavedTaskKind {
        match self {
            Self::Sql { .. } => SavedTaskKind::Sql,
            Self::Export { .. } => SavedTaskKind::Export,
            Self::Backup { .. } => SavedTaskKind::Backup,
            Self::Maintenance { .. } => SavedTaskKind::Maintenance,
        }
    }

    /// True when running this payload may mutate data or schema.
    ///
    /// Delegates to the shared statement classifier (`safety.rs`) so the same
    /// verbs that gate the workbench — including `CALL`/`DO`/`EXECUTE`, which
    /// the old token blacklist missed — also gate scheduled tasks (#375).
    pub fn is_destructive(&self) -> bool {
        use crate::domain::safety::{classify_script_safety, StatementSafety};
        match self {
            Self::Sql { sql, .. } => !matches!(classify_script_safety(sql), None | Some(StatementSafety::Read)),
            Self::Export { .. } => false,
            Self::Backup { .. } => false,
            Self::Maintenance { operation, .. } => {
                let op = operation.to_ascii_lowercase();
                op.contains("vacuum") || op.contains("reindex") || op.contains("cluster")
            }
        }
    }

    /// Reject payloads that embed obvious secrets.
    ///
    /// Two layers: a substring scan of the serialized payload (catches
    /// `password=…`/`api_key…` in any field) plus a token-level scan of SQL
    /// payloads for credential-bearing syntax such as `PASSWORD '…'`,
    /// `IDENTIFIED BY '…'`, `USING '…'` and `CREATE ROLE … PASSWORD '…'`
    /// (#375). Token matching keeps e.g. `passwords` or a column named
    /// `identified_by` from false-positiving.
    pub fn validate_no_embedded_secrets(&self) -> Result<(), String> {
        let blob = serde_json::to_string(self).unwrap_or_default().to_ascii_lowercase();
        for needle in ["password=", "password\":", "secret=", "api_key", "private_key"] {
            if blob.contains(needle) {
                return Err("saved task payloads must not embed secrets".to_owned());
            }
        }
        if let Self::Sql { sql, .. } = self {
            if sql_embeds_credential_literal(sql) {
                return Err("saved task payloads must not embed secrets".to_owned());
            }
        }
        Ok(())
    }
}

/// Token-level scan for credential-bearing SQL syntax.
///
/// Yields `(word, is_string_literal)` pairs so `PASSWORD 'hunter2'` is caught
/// while a column named `password` or a word inside a literal is not.
fn sql_embeds_credential_literal(sql: &str) -> bool {
    let mut tokens = Vec::new();
    let chars: Vec<char> = sql.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' || c == '"' {
            tokens.push((String::new(), true));
            i += 1;
            while i < chars.len() {
                if chars[i] == c {
                    if chars.get(i + 1) == Some(&c) {
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
        } else if c == '-' && chars.get(i + 1) == Some(&'-') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
        } else if c.is_alphanumeric() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            tokens.push((chars[start..i].iter().collect::<String>().to_uppercase(), false));
        } else {
            i += 1;
        }
    }
    for (index, (word, is_literal)) in tokens.iter().enumerate() {
        if *is_literal {
            continue;
        }
        match word.as_str() {
            // `PASSWORD 'literal'` / `IDENTIFIED BY 'literal'` / `USING 'literal'`
            "PASSWORD" if tokens.get(index + 1).is_some_and(|(_, lit)| *lit) => return true,
            "IDENTIFIED"
                if tokens.get(index + 1).is_some_and(|(w, _)| w == "BY")
                    && tokens.get(index + 2).is_some_and(|(_, lit)| *lit) =>
            {
                return true;
            }
            "USING" if tokens.get(index + 1).is_some_and(|(_, lit)| *lit) => return true,
            _ => {}
        }
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedTaskRunStatus {
    Success,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SavedTaskRunTrigger {
    #[default]
    Manual,
    Scheduled,
    Retry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MissedRunPolicy {
    /// Skip slots overdue by at least one full interval; schedule from "now".
    /// A slot less than one interval late is still current, allowing polling jitter.
    #[default]
    SkipMissed,
    /// Run once for the backlog, then advance to the next future slot.
    RunOnce,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskSchedule {
    pub enabled: bool,
    /// Simple interval schedule (seconds). Cron-like labels may be stored in `expression`.
    pub interval_secs: u64,
    /// Optional human/cron-like expression for display (e.g. `every 5m`).
    #[serde(default)]
    pub expression: String,
    pub next_run_at: Option<chrono::DateTime<chrono::Utc>>,
    pub last_scheduled_at: Option<chrono::DateTime<chrono::Utc>>,
    pub missed_run_policy: MissedRunPolicy,
    /// Max automatic retries after a failed scheduled run (0 = no retry).
    #[serde(default)]
    pub max_retries: u32,
    #[serde(default)]
    pub retry_count: u32,
    /// Explicit opt-in required before a destructive task can be scheduled.
    #[serde(default)]
    pub allow_destructive: bool,
}

impl TaskSchedule {
    pub fn every_secs(interval_secs: u64) -> Self {
        let interval_secs = interval_secs.max(1);
        Self {
            enabled: true,
            interval_secs,
            expression: format!("every {interval_secs}s"),
            next_run_at: Some(chrono::Utc::now() + chrono::Duration::seconds(interval_secs as i64)),
            last_scheduled_at: None,
            missed_run_policy: MissedRunPolicy::SkipMissed,
            max_retries: 0,
            retry_count: 0,
            allow_destructive: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTaskRun {
    pub id: Uuid,
    pub task_id: Uuid,
    pub status: SavedTaskRunStatus,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub finished_at: chrono::DateTime<chrono::Utc>,
    pub duration_ms: u64,
    pub message: String,
    #[serde(default)]
    pub trigger: SavedTaskRunTrigger,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTask {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    /// Connection id reference — secrets stay in the secret store.
    pub connection_id: String,
    pub payload: SavedTaskPayload,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    pub last_run: Option<SavedTaskRun>,
    #[serde(default)]
    pub schedule: Option<TaskSchedule>,
}

impl SavedTask {
    pub fn kind(&self) -> SavedTaskKind {
        self.payload.kind()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SavedTaskStore {
    pub version: u32,
    pub tasks: Vec<SavedTask>,
    pub runs: Vec<SavedTaskRun>,
}

impl SavedTaskStore {
    pub const CURRENT_VERSION: u32 = 1;
    pub const MAX_RUNS: usize = 200;

    pub fn new() -> Self {
        Self {
            version: Self::CURRENT_VERSION,
            tasks: Vec::new(),
            runs: Vec::new(),
        }
    }

    // cc-scan:allow COMPLEXITY — classifier/dispatch ladder — one case per branch
    pub fn upsert(&mut self, task: SavedTask) -> Result<(), String> {
        task.payload.validate_no_embedded_secrets()?;
        if task.name.trim().is_empty() {
            return Err("task name is required".to_owned());
        }
        if task.connection_id.trim().is_empty() {
            return Err("connection_id is required".to_owned());
        }
        if let Some(schedule) = &task.schedule {
            if schedule.enabled && task.payload.is_destructive() && !schedule.allow_destructive {
                return Err("destructive tasks cannot be scheduled without explicit allow_destructive".to_owned());
            }
            if schedule.enabled && schedule.interval_secs == 0 {
                return Err("schedule interval_secs must be >= 1".to_owned());
            }
        }
        if let Some(existing) = self.tasks.iter_mut().find(|t| t.id == task.id) {
            *existing = task;
        } else {
            self.tasks.push(task);
        }
        Ok(())
    }

    pub fn remove(&mut self, id: &Uuid) -> bool {
        let before = self.tasks.len();
        self.tasks.retain(|t| &t.id != id);
        self.runs.retain(|r| &r.task_id != id);
        before != self.tasks.len()
    }

    pub fn set_schedule_enabled(&mut self, id: &Uuid, enabled: bool) -> Result<(), String> {
        let Some(task) = self.tasks.iter_mut().find(|t| &t.id == id) else {
            return Err("task not found".to_owned());
        };
        let Some(schedule) = task.schedule.as_mut() else {
            return Err("task has no schedule".to_owned());
        };
        if enabled && task.payload.is_destructive() && !schedule.allow_destructive {
            return Err("destructive schedule blocked".to_owned());
        }
        if enabled && schedule.interval_secs == 0 {
            return Err("schedule interval_secs must be >= 1".to_owned());
        }
        schedule.enabled = enabled;
        if enabled && schedule.next_run_at.is_none() {
            schedule.next_run_at = Some(chrono::Utc::now() + chrono::Duration::seconds(schedule.interval_secs as i64));
        }
        task.updated_at = chrono::Utc::now();
        Ok(())
    }

    /// In-app scheduler tick. Returns task ids that should run now.
    ///
    /// Semantics: only while the app process is alive — there is no background daemon.
    /// Missed runs while the app was closed follow [`MissedRunPolicy`].
    /// A due slot becomes missed once it is a full interval overdue. Comparing
    /// timestamps for exact equality would skip ordinary, slightly late app ticks.
    pub fn due_scheduled_task_ids(&mut self, now: chrono::DateTime<chrono::Utc>) -> Vec<Uuid> {
        let mut due = Vec::new();
        for task in &mut self.tasks {
            let Some(schedule) = task.schedule.as_mut() else {
                continue;
            };
            if !schedule.enabled {
                continue;
            }
            if task.payload.is_destructive() && !schedule.allow_destructive {
                schedule.enabled = false;
                continue;
            }
            let Some(next) = schedule.next_run_at else {
                schedule.next_run_at = Some(now + chrono::Duration::seconds(schedule.interval_secs as i64));
                continue;
            };
            if next > now {
                continue;
            }
            // Deduplicate: do not fire twice for the same scheduled slot.
            if schedule.last_scheduled_at == Some(next) {
                schedule.next_run_at = Some(next + chrono::Duration::seconds(schedule.interval_secs as i64));
                continue;
            }
            let interval = chrono::Duration::seconds(schedule.interval_secs as i64);
            schedule.next_run_at = Some(now + interval);
            if schedule.missed_run_policy == MissedRunPolicy::SkipMissed && now - next >= interval {
                // Consume the backlog without dispatch; the next slot starts from now.
                continue;
            }
            schedule.last_scheduled_at = Some(next);
            due.push(task.id);
        }
        due
    }

    pub fn record_run(&mut self, run: SavedTaskRun) {
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id == run.task_id) {
            if let Some(schedule) = task.schedule.as_mut() {
                if run.trigger == SavedTaskRunTrigger::Scheduled || run.trigger == SavedTaskRunTrigger::Retry {
                    if run.status == SavedTaskRunStatus::Failed && schedule.retry_count < schedule.max_retries {
                        schedule.retry_count += 1;
                        // Retry soon while the app is still active.
                        schedule.next_run_at = Some(run.finished_at + chrono::Duration::seconds(5));
                    } else if run.status == SavedTaskRunStatus::Success {
                        schedule.retry_count = 0;
                    }
                }
            }
            task.last_run = Some(run.clone());
            task.updated_at = run.finished_at;
        }
        self.runs.insert(0, run);
        if self.runs.len() > Self::MAX_RUNS {
            self.runs.truncate(Self::MAX_RUNS);
        }
    }

    pub fn runs_for(&self, task_id: &Uuid) -> Vec<&SavedTaskRun> {
        self.runs.iter().filter(|r| &r.task_id == task_id).collect()
    }
}

#[cfg(test)]
#[path = "tests/saved_task_tests.rs"]
mod tests;
