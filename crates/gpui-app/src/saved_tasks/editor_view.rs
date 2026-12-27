//! Create and edit saved tasks (`SQL`, `Export`, `Backup`, `Maintenance`).

mod draft;
mod fields;
mod parameters;

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use db_pro_core::domain::saved_task::{
    MissedRunPolicy, SavedTask, SavedTaskKind, SavedTaskPayload, SavedTaskRun, TaskSchedule,
};
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::{
    input::{InputEvent, InputState, TextareaState},
    searchable_list::SearchableVec,
    select::{SelectEvent, SelectState},
    IndexPath,
};
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Window};
use uuid::Uuid;

use self::draft::{
    backup_seed, build_payload, connection_choices, export_seed, maintenance_seed, schedule_seed, EXPORT_FORMATS,
    MAINTENANCE_OPS,
};
#[allow(unused_imports)]
pub(super) use self::draft::{build_saved_task, TaskDraftData};
use super::view::TasksPanel;

pub(super) struct TaskEditor {
    pub(super) editing_id: Option<Uuid>,
    created_at: Option<DateTime<Utc>>,
    last_run: Option<SavedTaskRun>,
    existing_schedule: Option<TaskSchedule>,
    pub(super) kind: SavedTaskKind,
    name: Entity<InputState>,
    description: Entity<InputState>,
    connection_ids: Vec<String>,
    connection_select: Entity<SelectState<SearchableVec<String>>>,
    sql_input: Entity<TextareaState>,
    parameters: Vec<parameters::ParameterField>,
    connection_drivers: HashMap<String, String>,
    export_table: Entity<InputState>,
    export_format: Entity<SelectState<SearchableVec<String>>>,
    backup_path: Entity<InputState>,
    pub(super) backup_custom_format: bool,
    maintenance_op: Entity<SelectState<SearchableVec<String>>>,
    maintenance_target: Entity<InputState>,
    pub(super) schedule_enabled: bool,
    schedule_minutes: Entity<InputState>,
    pub(super) schedule_allow_destructive: bool,
    pub(super) missed_run_policy: MissedRunPolicy,
    pub(super) validation_error: Option<String>,
    pub(super) picker_pending: bool,
    _subscriptions: Vec<Subscription>,
}

pub(super) struct EditorSeed<'a> {
    pub(super) task: Option<&'a SavedTask>,
    pub(super) initial_kind: Option<SavedTaskKind>,
    pub(super) initial_sql: String,
    pub(super) active_connection: &'a UiConnectionSummary,
    pub(super) connections: &'a [UiConnectionSummary],
}

impl TaskEditor {
    pub(super) fn open(seed: EditorSeed<'_>, window: &mut Window, cx: &mut Context<TasksPanel>) -> Self {
        let existing = seed.task;
        let kind = existing.map_or(seed.initial_kind.unwrap_or(SavedTaskKind::Sql), SavedTask::kind);
        let name_val = existing.map_or_else(String::new, |task| task.name.clone());
        let desc_val = existing.map_or_else(String::new, |task| task.description.clone());
        let target_conn_id = existing
            .map(|task| task.connection_id.as_str())
            .unwrap_or(&seed.active_connection.id);

        let (conn_ids, conn_labels, selected_conn) =
            connection_choices(seed.connections, seed.active_connection, target_conn_id);
        let connection_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(conn_labels),
                Some(IndexPath::new(selected_conn)),
                window,
                cx,
            )
            .searchable(true)
        });

        let payload = existing.map(|task| &task.payload);
        let sql_val = match payload {
            Some(SavedTaskPayload::Sql { sql, .. }) => sql.clone(),
            _ => seed.initial_sql,
        };
        let parameter_seeds = match payload {
            Some(SavedTaskPayload::Sql { parameters, .. }) => parameters.clone(),
            _ => Vec::new(),
        };
        let connection_drivers = seed
            .connections
            .iter()
            .chain([seed.active_connection])
            .map(|connection| (connection.id.clone(), connection.driver.clone()))
            .collect();
        let (table_val, fmt_idx) = export_seed(payload);
        let (backup_val, custom_fmt) = backup_seed(payload);
        let (maint_idx, maint_target_val) = maintenance_seed(payload);
        let (sched_enabled, mins_val, allow_destr, policy) = schedule_seed(existing);

        let name = new_input(window, cx, "Task name", &name_val);
        let description = new_input(window, cx, "Description (optional)", &desc_val);
        let sql_input = new_textarea(window, cx, "SELECT ...", &sql_val);
        let export_table = new_input(window, cx, "schema.table", &table_val);
        let export_format = cx.new(|cx| {
            let items = EXPORT_FORMATS.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
            SelectState::new(SearchableVec::new(items), Some(IndexPath::new(fmt_idx)), window, cx)
        });
        let backup_path = new_input(window, cx, "/path/to/backup.sql", &backup_val);
        let maintenance_op = cx.new(|cx| {
            let items = MAINTENANCE_OPS.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
            SelectState::new(SearchableVec::new(items), Some(IndexPath::new(maint_idx)), window, cx)
        });
        let maintenance_target = new_input(window, cx, "schema.table (empty = whole db)", &maint_target_val);
        let schedule_minutes = new_input(window, cx, "Minutes", &mins_val);

        let subscriptions = vec![
            subscribe_input(&name, cx),
            cx.subscribe_in(&sql_input, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.sync_editor_parameters(window, cx);
                }
            }),
            // The engine decides which spellings are placeholders.
            cx.subscribe_in(&connection_select, window, |this, _, event, window, cx| {
                if matches!(event, SelectEvent::<SearchableVec<String>>::Confirm(_)) {
                    this.sync_editor_parameters(window, cx);
                }
            }),
            subscribe_input(&export_table, cx),
            subscribe_input(&backup_path, cx),
            subscribe_input(&schedule_minutes, cx),
            cx.subscribe(
                &maintenance_op,
                |_, _, event: &SelectEvent<SearchableVec<String>>, cx| {
                    if matches!(event, SelectEvent::Confirm(_)) {
                        cx.notify();
                    }
                },
            ),
        ];

        let mut editor = Self {
            editing_id: existing.map(|task| task.id),
            created_at: existing.map(|task| task.created_at),
            last_run: existing.and_then(|task| task.last_run.clone()),
            existing_schedule: existing.and_then(|task| task.schedule.clone()),
            kind,
            name,
            description,
            connection_ids: conn_ids,
            connection_select,
            sql_input,
            parameters: Vec::new(),
            connection_drivers,
            export_table,
            export_format,
            backup_path,
            backup_custom_format: custom_fmt,
            maintenance_op,
            maintenance_target,
            schedule_enabled: sched_enabled,
            schedule_minutes,
            schedule_allow_destructive: allow_destr,
            missed_run_policy: policy,
            validation_error: None,
            picker_pending: false,
            _subscriptions: subscriptions,
        };
        editor.sync_parameters(&parameter_seeds, window, cx);
        editor
    }

    pub(super) fn set_sql(&mut self, sql: &str, window: &mut Window, cx: &mut App) {
        self.sql_input.update(cx, |input, cx| input.set_value(sql, window, cx));
        self.sync_parameters(&[], window, cx);
    }

    pub(super) fn set_backup_path(&self, path: &str, window: &mut Window, cx: &mut App) {
        self.backup_path
            .update(cx, |input, cx| input.set_value(path, window, cx));
    }

    pub(super) fn set_schedule_minutes(&self, minutes: u64, window: &mut Window, cx: &mut App) {
        self.schedule_minutes
            .update(cx, |input, cx| input.set_value(minutes.to_string(), window, cx));
    }

    pub(super) fn selected_connection_id(&self, cx: &App) -> String {
        let index = self
            .connection_select
            .read(cx)
            .selected_index(cx)
            .map(|path| path.row)
            .unwrap_or_default();
        self.connection_ids.get(index).cloned().unwrap_or_default()
    }

    pub(super) fn build_task(&self, cx: &App) -> Result<SavedTask, String> {
        let export_format = self
            .export_format
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_else(|| "csv".to_owned());
        let maintenance_op = self
            .maintenance_op
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_else(|| "vacuum".to_owned());
        let data = TaskDraftData {
            existing_id: self.editing_id,
            created_at: self.created_at,
            last_run: self.last_run.clone(),
            existing_schedule: self.existing_schedule.clone(),
            kind: self.kind,
            name: self.name.read(cx).value().to_string(),
            description: self.description.read(cx).value().to_string(),
            connection_id: self.selected_connection_id(cx),
            sql: self.sql_input.read(cx).value().to_string(),
            parameters: self.parameter_values(cx),
            export_table: self.export_table.read(cx).value().to_string(),
            export_format,
            backup_path: self.backup_path.read(cx).value().to_string(),
            backup_custom_format: self.backup_custom_format,
            maintenance_op,
            maintenance_target: self.maintenance_target.read(cx).value().to_string(),
            schedule_enabled: self.schedule_enabled,
            schedule_minutes_raw: self.schedule_minutes.read(cx).value().to_string(),
            schedule_allow_destructive: self.schedule_allow_destructive,
            missed_run_policy: self.missed_run_policy,
        };
        build_saved_task(data, Utc::now())
    }

    fn is_current_payload_destructive(&self, cx: &App) -> bool {
        let data = TaskDraftData {
            existing_id: self.editing_id,
            created_at: None,
            last_run: None,
            existing_schedule: None,
            kind: self.kind,
            name: "check".to_owned(),
            description: String::new(),
            connection_id: "check".to_owned(),
            sql: self.sql_input.read(cx).value().to_string(),
            parameters: Vec::new(),
            export_table: String::new(),
            export_format: "csv".to_owned(),
            backup_path: String::new(),
            backup_custom_format: false,
            maintenance_op: self
                .maintenance_op
                .read(cx)
                .selected_value()
                .cloned()
                .unwrap_or_else(|| "vacuum".to_owned()),
            maintenance_target: String::new(),
            schedule_enabled: false,
            schedule_minutes_raw: "5".to_owned(),
            schedule_allow_destructive: false,
            missed_run_policy: MissedRunPolicy::SkipMissed,
        };
        build_payload(&data).is_ok_and(|payload| payload.is_destructive())
    }
}

impl TasksPanel {
    fn sync_editor_parameters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor {
            editor.sync_parameters(&[], window, cx);
            cx.notify();
        }
    }
}

fn new_input(window: &mut Window, cx: &mut App, placeholder: &'static str, initial: &str) -> Entity<InputState> {
    let initial = initial.to_owned();
    cx.new(|cx| {
        let mut input = InputState::new(window, cx).placeholder(placeholder);
        if !initial.is_empty() {
            input.set_value(&initial, window, cx);
        }
        input
    })
}

fn new_textarea(window: &mut Window, cx: &mut App, placeholder: &'static str, initial: &str) -> Entity<TextareaState> {
    let initial = initial.to_owned();
    cx.new(|cx| {
        let mut area = TextareaState::new(window, cx).placeholder(placeholder);
        if !initial.is_empty() {
            area.set_value(&initial, window, cx);
        }
        area
    })
}

fn subscribe_input<T: gpui_kit::EventEmitter<InputEvent> + 'static>(
    entity: &Entity<T>,
    cx: &mut Context<TasksPanel>,
) -> Subscription {
    cx.subscribe(entity, |_, _, event, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    })
}
