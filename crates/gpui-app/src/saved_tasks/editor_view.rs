//! Create and edit saved tasks (`SQL`, `Export`, `Backup`, `Maintenance`).

use chrono::{DateTime, Utc};
use db_pro_core::domain::saved_task::{
    MissedRunPolicy, SavedTask, SavedTaskKind, SavedTaskPayload, SavedTaskRun, TaskSchedule,
};
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    group_box::{GroupBox, GroupBoxVariants as _},
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    label::Label,
    searchable_list::SearchableVec,
    select::{Select, SelectEvent, SelectState},
    switch::Switch,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Disableable as _, IndexPath, Sizable as _,
};
use gpui_kit::{
    div, px, AnyElement, App, AppContext as _, Context, Entity, IntoElement as _, ParentElement as _, Styled as _,
    Subscription, Window,
};
use uuid::Uuid;

use super::scheduler;
use super::view::TasksPanel;

const EXPORT_FORMATS: [&str; 3] = ["csv", "tsv", "json"];
const MAINTENANCE_OPS: [&str; 2] = ["vacuum", "analyze"];
const SCHEDULE_PRESETS: [(u64, &str); 4] = [(1, "1m"), (5, "5m"), (15, "15m"), (60, "60m")];

/// Pure form values extracted from GPUI inputs for validation and persistence.
pub(super) struct TaskDraftData {
    pub(super) existing_id: Option<Uuid>,
    pub(super) created_at: Option<DateTime<Utc>>,
    pub(super) last_run: Option<SavedTaskRun>,
    pub(super) existing_schedule: Option<TaskSchedule>,
    pub(super) kind: SavedTaskKind,
    pub(super) name: String,
    pub(super) description: String,
    pub(super) connection_id: String,
    pub(super) sql: String,
    pub(super) export_table: String,
    pub(super) export_format: String,
    pub(super) backup_path: String,
    pub(super) backup_custom_format: bool,
    pub(super) maintenance_op: String,
    pub(super) maintenance_target: String,
    pub(super) schedule_enabled: bool,
    pub(super) schedule_minutes_raw: String,
    pub(super) schedule_allow_destructive: bool,
    pub(super) missed_run_policy: MissedRunPolicy,
}

/// Validates and constructs a [`SavedTask`] from pure form values.
pub(super) fn build_saved_task(data: TaskDraftData, now: DateTime<Utc>) -> Result<SavedTask, String> {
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

fn build_payload(data: &TaskDraftData) -> Result<SavedTaskPayload, String> {
    match data.kind {
        SavedTaskKind::Sql => {
            if data.sql.trim().is_empty() {
                return Err("SQL payload cannot be empty.".to_owned());
            }
            Ok(SavedTaskPayload::Sql { sql: data.sql.clone() })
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
    pub(super) initial_sql: String,
    pub(super) active_connection: &'a UiConnectionSummary,
    pub(super) connections: &'a [UiConnectionSummary],
}

impl TaskEditor {
    pub(super) fn open(seed: EditorSeed<'_>, window: &mut Window, cx: &mut Context<TasksPanel>) -> Self {
        let existing = seed.task;
        let kind = existing.map_or(SavedTaskKind::Sql, SavedTask::kind);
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
            Some(SavedTaskPayload::Sql { sql }) => sql.clone(),
            _ => seed.initial_sql,
        };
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
            subscribe_input(&sql_input, cx),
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

        Self {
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
        }
    }

    pub(super) fn set_sql(&self, sql: &str, window: &mut Window, cx: &mut App) {
        self.sql_input.update(cx, |input, cx| input.set_value(sql, window, cx));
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

    pub(super) fn render(&self, is_orphaned: bool, cx: &mut Context<TasksPanel>) -> AnyElement {
        let title = if self.editing_id.is_some() {
            "Edit task"
        } else {
            "New task"
        };
        let mut box_el = GroupBox::new()
            .id("saved-task-editor")
            .outline()
            .title(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(div().text_size(px(14.)).child(Label::new(title)))
                    .when_tag(is_orphaned),
            )
            .child(self.render_kind_tabs(cx))
            .child(self.render_identity_fields(cx))
            .child(self.render_payload_fields(cx))
            .child(self.render_schedule_fields(cx));

        if let Some(error) = &self.validation_error {
            box_el = box_el.child(Label::new(error.clone()).text_color(cx.theme().danger));
        }
        box_el.child(self.render_actions(cx)).into_any_element()
    }

    fn render_kind_tabs(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        const KINDS: [SavedTaskKind; 4] = [
            SavedTaskKind::Sql,
            SavedTaskKind::Export,
            SavedTaskKind::Backup,
            SavedTaskKind::Maintenance,
        ];
        let selected = KINDS.iter().position(|kind| *kind == self.kind).unwrap_or(0);
        TabBar::new("task-editor-kind")
            .segmented()
            .selected_index(selected)
            .children(KINDS.iter().map(|kind| Tab::new().label(kind.label())))
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let (Some(editor), Some(kind)) = (&mut this.editor, KINDS.get(*index)) {
                    editor.kind = *kind;
                    editor.validation_error = None;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn render_identity_fields(&self, cx: &Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .child(field_col("Name", px(220.), Input::new(&self.name), cx))
            .child(field_col("Description", px(260.), Input::new(&self.description), cx))
            .child(field_col(
                "Connection",
                px(240.),
                Select::new(&self.connection_select).placeholder("Choose connection"),
                cx,
            ))
            .into_any_element()
    }

    fn render_payload_fields(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        match self.kind {
            SavedTaskKind::Sql => self.render_sql_fields(cx),
            SavedTaskKind::Export => self.render_export_fields(cx),
            SavedTaskKind::Backup => self.render_backup_fields(cx),
            SavedTaskKind::Maintenance => self.render_maintenance_fields(cx),
        }
    }

    fn render_sql_fields(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Label::new("SQL script").text_color(cx.theme().muted_foreground))
                    .child(
                        Button::new("task-editor-load-active-sql")
                            .ghost()
                            .small()
                            .label("Use active query tab SQL")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let sql = this.query.read(cx).active_document(cx).1;
                                if let Some(editor) = &this.editor {
                                    editor.set_sql(&sql, window, cx);
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(Textarea::new(&self.sql_input).h(px(110.)).w_full())
            .into_any_element()
    }

    fn render_export_fields(&self, cx: &Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .child(field_col(
                "Table (schema.table)",
                px(260.),
                Input::new(&self.export_table),
                cx,
            ))
            .child(field_col("Format", px(140.), Select::new(&self.export_format), cx))
            .into_any_element()
    }

    fn render_backup_fields(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_2()
                    .child(field_col(
                        "Backup output path",
                        px(360.),
                        Input::new(&self.backup_path),
                        cx,
                    ))
                    .child(
                        Button::new("task-editor-pick-backup-path")
                            .secondary()
                            .label(if self.picker_pending { "Opening…" } else { "Browse…" })
                            .disabled(self.picker_pending)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.pick_backup_path(window, cx);
                            })),
                    ),
            )
            .child(
                Checkbox::new("task-editor-backup-custom-format")
                    .label("Custom archive format (pg_dump -Fc)")
                    .checked(self.backup_custom_format)
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.backup_custom_format = *checked;
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_maintenance_fields(&self, cx: &Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .child(field_col("Operation", px(160.), Select::new(&self.maintenance_op), cx))
            .child(field_col(
                "Target table (optional)",
                px(260.),
                Input::new(&self.maintenance_target),
                cx,
            ))
            .into_any_element()
    }

    fn render_schedule_fields(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        let destructive = self.is_current_payload_destructive(cx);
        let mut block = div().flex().flex_col().gap_2().pt_1().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(Label::new("Run automatically while DB Pro is open"))
                .child(
                    Switch::new("task-editor-schedule-enabled")
                        .checked(self.schedule_enabled)
                        .on_change(cx.listener(|this, checked, _, cx| {
                            if let Some(editor) = &mut this.editor {
                                editor.schedule_enabled = *checked;
                                editor.validation_error = None;
                            }
                            cx.notify();
                        })),
                ),
        );
        if self.schedule_enabled {
            block = block.child(self.render_schedule_controls(destructive, cx));
        }
        block.into_any_element()
    }

    fn render_schedule_controls(&self, destructive: bool, cx: &mut Context<TasksPanel>) -> AnyElement {
        let mut row = div().flex().flex_wrap().items_end().gap_2().child(field_col(
            "Every (minutes)",
            px(110.),
            Input::new(&self.schedule_minutes),
            cx,
        ));
        row = self.append_schedule_presets(row, cx);
        let mut wrapper = div().flex().flex_col().gap_2().child(row);
        if destructive {
            wrapper = wrapper.child(
                Checkbox::new("task-editor-allow-destructive")
                    .label("Allow running destructive SQL or maintenance on schedule")
                    .checked(self.schedule_allow_destructive)
                    .on_change(cx.listener(|this, checked, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.schedule_allow_destructive = *checked;
                            editor.validation_error = None;
                        }
                        cx.notify();
                    })),
            );
        }
        wrapper.into_any_element()
    }

    fn append_schedule_presets(&self, mut row: gpui_kit::Div, cx: &mut Context<TasksPanel>) -> gpui_kit::Div {
        for (mins, label) in SCHEDULE_PRESETS {
            row = row.child(
                Button::new(format!("task-editor-preset-{mins}"))
                    .secondary()
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(editor) = &this.editor {
                            editor.set_schedule_minutes(mins, window, cx);
                        }
                        cx.notify();
                    })),
            );
        }
        row.child(
            Button::new("task-editor-missed-policy")
                .secondary()
                .small()
                .label(match self.missed_run_policy {
                    MissedRunPolicy::SkipMissed => "Missed: Skip",
                    MissedRunPolicy::RunOnce => "Missed: Catch up once",
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(editor) = &mut this.editor {
                        editor.missed_run_policy = match editor.missed_run_policy {
                            MissedRunPolicy::SkipMissed => MissedRunPolicy::RunOnce,
                            MissedRunPolicy::RunOnce => MissedRunPolicy::SkipMissed,
                        };
                    }
                    cx.notify();
                })),
        )
    }

    fn render_actions(&self, cx: &mut Context<TasksPanel>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("task-editor-save")
                    .primary()
                    .label(if self.editing_id.is_some() {
                        "Save changes"
                    } else {
                        "Create task"
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.save_editor(cx))),
            )
            .child(
                Button::new("task-editor-cancel")
                    .secondary()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editor = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}

trait OrphanTagExt: Sized {
    fn when_tag(self, is_orphaned: bool) -> Self;
}

impl OrphanTagExt for gpui_kit::Div {
    fn when_tag(self, is_orphaned: bool) -> Self {
        if is_orphaned {
            self.child(Tag::warning().outline().small().child("Orphaned connection"))
        } else {
            self
        }
    }
}

fn field_col(
    label: &'static str,
    width: gpui_kit::Pixels,
    control: impl gpui_kit::IntoElement,
    cx: &App,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .w(width)
        .child(
            div()
                .text_size(px(12.))
                .child(Label::new(label).text_color(cx.theme().muted_foreground)),
        )
        .child(control)
        .into_any_element()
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

fn connection_choices(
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

fn export_seed(payload: Option<&SavedTaskPayload>) -> (String, usize) {
    let Some(SavedTaskPayload::Export { table, format }) = payload else {
        return (String::new(), 0);
    };
    let idx = EXPORT_FORMATS
        .iter()
        .position(|fmt| fmt.eq_ignore_ascii_case(format))
        .unwrap_or(0);
    (table.clone().unwrap_or_default(), idx)
}

fn backup_seed(payload: Option<&SavedTaskPayload>) -> (String, bool) {
    match payload {
        Some(SavedTaskPayload::Backup {
            output_path,
            custom_format,
        }) => (output_path.clone(), *custom_format),
        _ => (String::new(), false),
    }
}

fn maintenance_seed(payload: Option<&SavedTaskPayload>) -> (usize, String) {
    let Some(SavedTaskPayload::Maintenance { operation, target }) = payload else {
        return (0, String::new());
    };
    let idx = MAINTENANCE_OPS
        .iter()
        .position(|op| op.eq_ignore_ascii_case(operation))
        .unwrap_or(0);
    (idx, target.clone().unwrap_or_default())
}

fn schedule_seed(task: Option<&SavedTask>) -> (bool, String, bool, MissedRunPolicy) {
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
