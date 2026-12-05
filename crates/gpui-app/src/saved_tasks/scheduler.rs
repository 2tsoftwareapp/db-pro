//! In-app saved task scheduler helpers (wall-clock cadence and due-slot extraction).

use std::time::Duration;

use chrono::{DateTime, Utc};
use db_pro_core::domain::saved_task::{MissedRunPolicy, SavedTask, SavedTaskRunTrigger, SavedTaskStore, TaskSchedule};
use uuid::Uuid;

/// Floor for scheduler-driven wakeups: due/imminent slots fire promptly.
pub(crate) const SCHEDULER_FLOOR: Duration = Duration::from_millis(50);

/// Ceiling for a single scheduler sleep: caps idle wakeups at 5 minutes.
pub(crate) const SCHEDULER_CAP: Duration = Duration::from_secs(300);

/// Computes the next sleep duration for the in-app scheduler loop.
///
/// - When work is in-flight or a due/unassigned slot exists, returns [`SCHEDULER_FLOOR`] (50ms).
/// - When idle (no enabled schedules) or the next deadline exceeds 300s, returns [`SCHEDULER_CAP`] (300s).
/// - Otherwise returns the remaining duration clamped to `[50ms, 300s]`.
pub(crate) fn next_scheduler_delay(store: &SavedTaskStore, has_inflight: bool, now: DateTime<Utc>) -> Duration {
    if has_inflight {
        return SCHEDULER_FLOOR;
    }
    let min_remaining_ms = store
        .tasks
        .iter()
        .filter_map(|task| task.schedule.as_ref())
        .filter(|schedule| schedule.enabled)
        .map(|schedule| match schedule.next_run_at {
            None => 0,
            Some(next) => (next - now).num_milliseconds(),
        })
        .min();

    let Some(remaining_ms) = min_remaining_ms else {
        return SCHEDULER_CAP;
    };
    let floor_ms = SCHEDULER_FLOOR.as_millis() as i64;
    let cap_ms = SCHEDULER_CAP.as_millis() as i64;
    Duration::from_millis(remaining_ms.clamp(floor_ms, cap_ms) as u64)
}

/// Builds a [`TaskSchedule`] configured for `interval_minutes` from `now`.
pub(crate) fn build_schedule(
    interval_minutes: u64,
    allow_destructive: bool,
    missed_run_policy: MissedRunPolicy,
    now: DateTime<Utc>,
) -> Result<TaskSchedule, String> {
    if interval_minutes == 0 {
        return Err("Schedule interval must be at least 1 minute.".to_owned());
    }
    let interval_secs = interval_minutes.saturating_mul(60);
    Ok(TaskSchedule {
        enabled: true,
        interval_secs,
        expression: format!("every {}", format_interval(interval_secs)),
        next_run_at: Some(now + chrono::Duration::seconds(interval_secs as i64)),
        last_scheduled_at: None,
        missed_run_policy,
        max_retries: 0,
        retry_count: 0,
        allow_destructive,
    })
}

/// Enables (or updates) an in-app interval schedule for `task_id`.
pub(crate) fn enable_schedule(
    store: &mut SavedTaskStore,
    task_id: Uuid,
    interval_minutes: u64,
    allow_destructive: bool,
    now: DateTime<Utc>,
) -> Result<(), String> {
    let Some(task) = store.tasks.iter_mut().find(|task| task.id == task_id) else {
        return Err("Saved task not found.".to_owned());
    };
    if task.payload.is_destructive() && !allow_destructive {
        return Err("Destructive tasks require explicit confirmation to schedule.".to_owned());
    }
    let policy = task
        .schedule
        .as_ref()
        .map_or(MissedRunPolicy::SkipMissed, |schedule| schedule.missed_run_policy);
    let max_retries = task.schedule.as_ref().map_or(0, |schedule| schedule.max_retries);
    let mut schedule = build_schedule(interval_minutes, allow_destructive, policy, now)?;
    schedule.max_retries = max_retries;
    task.schedule = Some(schedule);
    task.updated_at = now;
    Ok(())
}

/// Pauses an existing schedule for `task_id` without discarding its interval settings.
pub(crate) fn disable_schedule(store: &mut SavedTaskStore, task_id: Uuid) -> Result<(), String> {
    store.set_schedule_enabled(&task_id, false)
}

/// Advances due schedules and returns the cloned [`SavedTask`]s that are ready to run at `now`.
pub(crate) fn take_due_tasks(store: &mut SavedTaskStore, now: DateTime<Utc>) -> Vec<SavedTask> {
    let due_ids = store.due_scheduled_task_ids(now);
    due_ids
        .into_iter()
        .filter_map(|id| store.tasks.iter().find(|task| task.id == id).cloned())
        .collect()
}

/// Returns [`SavedTaskRunTrigger::Retry`] when the task is retrying after a failure,
/// otherwise [`SavedTaskRunTrigger::Scheduled`].
pub(crate) fn trigger_for_task(task: &SavedTask) -> SavedTaskRunTrigger {
    if task.schedule.as_ref().is_some_and(|schedule| schedule.retry_count > 0) {
        SavedTaskRunTrigger::Retry
    } else {
        SavedTaskRunTrigger::Scheduled
    }
}

/// Formats an interval in seconds into a compact human label (e.g. `5m`, `1h`, `90s`).
pub(crate) fn format_interval(interval_secs: u64) -> String {
    if interval_secs >= 3600 && interval_secs.is_multiple_of(3600) {
        format!("{}h", interval_secs / 3600)
    } else if interval_secs >= 60 && interval_secs.is_multiple_of(60) {
        format!("{}m", interval_secs / 60)
    } else {
        format!("{interval_secs}s")
    }
}

/// Formats a schedule status pill such as `Every 5m · Next in 4m` or `Paused · Every 5m`.
pub(crate) fn format_schedule_pill(schedule: &TaskSchedule, now: DateTime<Utc>) -> String {
    let interval = format_interval(schedule.interval_secs);
    if !schedule.enabled {
        return format!("Paused · Every {interval}");
    }
    let Some(next) = schedule.next_run_at else {
        return format!("Every {interval} · Due now");
    };
    let remaining_secs = (next - now).num_seconds();
    if remaining_secs <= 0 {
        return format!("Every {interval} · Due now");
    }
    if remaining_secs < 60 {
        return format!("Every {interval} · Next in {remaining_secs}s");
    }
    if remaining_secs < 3600 {
        let mins = (remaining_secs + 59) / 60;
        return format!("Every {interval} · Next in {mins}m");
    }
    let hours = remaining_secs / 3600;
    let mins = (remaining_secs % 3600) / 60;
    if mins == 0 {
        format!("Every {interval} · Next in {hours}h")
    } else {
        format!("Every {interval} · Next in {hours}h {mins}m")
    }
}
