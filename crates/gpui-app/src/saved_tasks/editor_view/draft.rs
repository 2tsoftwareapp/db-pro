//! Pure form validation, task construction, and seed extraction for the saved task editor.

use chrono::{DateTime, Utc};
use db_pro_core::domain::query::parameter_binding::ParameterDefault;
use db_pro_core::domain::saved_task::{
    MissedRunPolicy, SavedTask, SavedTaskKind, SavedTaskPayload, SavedTaskRun, TaskSchedule,
};
use db_pro_protocol::UiConnectionSummary;
use uuid::Uuid;

use crate::saved_tasks::scheduler;

pub(super) const EXPORT_FORMATS: [&str; 3] = ["csv", "tsv", "json"];
pub(super) const MAINTENANCE_OPS: [&str; 2] = ["vacuum", "analyze"];

/// Pure form values extracted from GPUI inputs for validation and persistence.
pub(in crate::saved_tasks) struct TaskDraftData {
    pub(in crate::saved_tasks) existing_id: Option<Uuid>,
    pub(in crate::saved_tasks) created_at: Option<DateTime<Utc>>,
    pub(in crate::saved_tasks) last_run: Option<SavedTaskRun>,
    pub(in crate::saved_tasks) existing_schedule: Option<TaskSchedule>,
    pub(in crate::saved_tasks) kind: SavedTaskKind,
    pub(in crate::saved_tasks) name: String,
    pub(in crate::saved_tasks) description: String,
    pub(in crate::saved_tasks) connection_id: String,
    pub(in crate::saved_tasks) sql: String,
    pub(in crate::saved_tasks) parameters: Vec<ParameterDefault>,
    pub(in crate::saved_tasks) export_table: String,
    pub(in crate::saved_tasks) export_format: String,
    pub(in crate::saved_tasks) backup_path: String,
    pub(in crate::saved_tasks) backup_custom_format: bool,
    pub(in crate::saved_tasks) maintenance_op: String,
    pub(in crate::saved_tasks) maintenance_target: String,
    pub(in crate::saved_tasks) schedule_enabled: bool,
    pub(in crate::saved_tasks) schedule_minutes_raw: String,
    pub(in crate::saved_tasks) schedule_allow_destructive: bool,
    pub(in crate::saved_tasks) missed_run_policy: MissedRunPolicy,
}

/// Validates and constructs a [`SavedTask`] from pure form values.
pub(in crate::saved_tasks) fn build_saved_task(data: TaskDraftData, now: DateTime<Utc>) -> Result<SavedTask, String> {
    let name = data.name.trim().to_owned();
    if name.is_empty() {
        return Err("Task name is required.".to_owned());
    }
    if data.connection_id.trim().is_empty() {
        return Err("Select a target connection.".to_owned());
    }
    let payload = build_payload(&data)?;
    payload.validate_no_embedded_secrets()?;

    let schedule = build_draft_schedule(&data, &payload, now)?;
    Ok(SavedTask {
        id: data.existing_id.unwrap_or_else(Uuid::new_v4),
        name,
        description: data.description.trim().to_owned(),
        connection_id: data.connection_id,
        payload,
        created_at: data.created_at.unwrap_or(now),
        updated_at: now,
        last_run: data.last_run,
        schedule,
    })
}

pub(super) fn build_payload(data: &TaskDraftData) -> Result<SavedTaskPayload, String> {
    match data.kind {
        SavedTaskKind::Sql => {
            if data.sql.trim().is_empty() {
                return Err("SQL payload cannot be empty.".to_owned());
            }
            Ok(SavedTaskPayload::Sql {
                sql: data.sql.clone(),
                parameters: data.parameters.clone(),
            })
        }
        SavedTaskKind::Export => {
            let table = data.export_table.trim();
            if table.is_empty() {
                return Err("Export task requires a table name.".to_owned());
            }
            let format = data.export_format.trim().to_ascii_lowercase();
            if !EXPORT_FORMATS.contains(&format.as_str()) {
                return Err("Export format must be csv, tsv, or json.".to_owned());
            }
            Ok(SavedTaskPayload::Export {
                table: Some(table.to_owned()),
                format,
            })
        }
        SavedTaskKind::Backup => {
            let output_path = data.backup_path.trim().to_owned();
            if output_path.is_empty() {
                return Err("Backup task requires an output path.".to_owned());
            }
            Ok(SavedTaskPayload::Backup {
                output_path,
                custom_format: data.backup_custom_format,
            })
        }
        SavedTaskKind::Maintenance => {
            let operation = data.maintenance_op.trim().to_ascii_lowercase();
            if !MAINTENANCE_OPS.contains(&operation.as_str()) {
                return Err("Maintenance operation must be vacuum or analyze.".to_owned());
            }
            let target = data.maintenance_target.trim();
            Ok(SavedTaskPayload::Maintenance {
                operation,
                target: (!target.is_empty()).then(|| target.to_owned()),
            })
        }
    }
}

fn build_draft_schedule(
    data: &TaskDraftData,
    payload: &SavedTaskPayload,
    now: DateTime<Utc>,
) -> Result<Option<TaskSchedule>, String> {
    if !data.schedule_enabled {
        return Ok(data.existing_schedule.as_ref().map(|existing| TaskSchedule {
            enabled: false,
            ..existing.clone()
        }));
    }
    let minutes = data
        .schedule_minutes_raw
        .trim()
        .parse::<u64>()
        .map_err(|_| "Schedule interval must be a positive whole number of minutes.".to_owned())?;
    if payload.is_destructive() && !data.schedule_allow_destructive {
        return Err("Destructive tasks require explicit confirmation to run on a schedule.".to_owned());
    }
    let mut schedule =
        scheduler::build_schedule(minutes, data.schedule_allow_destructive, data.missed_run_policy, now)?;
    if let Some(existing) = &data.existing_schedule {
        schedule.max_retries = existing.max_retries;
    }
    Ok(Some(schedule))
}

pub(super) fn connection_choices(
    connections: &[UiConnectionSummary],
    active: &UiConnectionSummary,
    target_id: &str,
) -> (Vec<String>, Vec<String>, usize) {
    let mut ids = Vec::new();
    let mut labels = Vec::new();
    let mut list = connections.to_vec();
    if !list.iter().any(|c| c.id == active.id) {
        list.insert(0, active.clone());
    }
    for conn in &list {
        ids.push(conn.id.clone());
        labels.push(format!("{} ({})", conn.name, conn.driver));
    }
    if !ids.iter().any(|id| id == target_id) && !target_id.is_empty() {
        ids.insert(0, target_id.to_owned());
        labels.insert(0, format!("Deleted connection ({target_id})"));
    }
    let selected = ids.iter().position(|id| id == target_id).unwrap_or(0);
    (ids, labels, selected)
}

pub(super) fn export_seed(payload: Option<&SavedTaskPayload>) -> (String, usize) {
    let Some(SavedTaskPayload::Export { table, format }) = payload else {
        return (String::new(), 0);
    };
    let idx = EXPORT_FORMATS
        .iter()
        .position(|fmt| fmt.eq_ignore_ascii_case(format))
        .unwrap_or(0);
    (table.clone().unwrap_or_default(), idx)
}

pub(super) fn backup_seed(payload: Option<&SavedTaskPayload>) -> (String, bool) {
    match payload {
        Some(SavedTaskPayload::Backup {
            output_path,
            custom_format,
        }) => (output_path.clone(), *custom_format),
        _ => (String::new(), false),
    }
}

pub(super) fn maintenance_seed(payload: Option<&SavedTaskPayload>) -> (usize, String) {
    let Some(SavedTaskPayload::Maintenance { operation, target }) = payload else {
        return (0, String::new());
    };
    let idx = MAINTENANCE_OPS
        .iter()
        .position(|op| op.eq_ignore_ascii_case(operation))
        .unwrap_or(0);
    (idx, target.clone().unwrap_or_default())
}

pub(super) fn schedule_seed(task: Option<&SavedTask>) -> (bool, String, bool, MissedRunPolicy) {
    let Some(schedule) = task.and_then(|t| t.schedule.as_ref()) else {
        return (false, "5".to_owned(), false, MissedRunPolicy::SkipMissed);
    };
    let mins = (schedule.interval_secs / 60).max(1);
    (
        schedule.enabled,
        mins.to_string(),
        schedule.allow_destructive,
        schedule.missed_run_policy,
    )
}
