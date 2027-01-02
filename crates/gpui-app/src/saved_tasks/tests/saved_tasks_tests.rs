use db_pro_core::domain::query::parameter_binding::{ParameterDefault, ParameterValueKind};
use db_pro_core::domain::query::QueryParam;
use std::time::Duration;

use chrono::{Duration as ChronoDuration, TimeZone as _, Utc};
use db_pro_core::domain::saved_task::{
    MissedRunPolicy, SavedTask, SavedTaskKind, SavedTaskPayload, SavedTaskRun, SavedTaskRunStatus, SavedTaskRunTrigger,
    SavedTaskStore, TaskSchedule,
};
use db_pro_protocol::{TaskBridge, UiConnectionSummary};

use super::editor_view::{build_saved_task, TaskDraftData};
use super::view::{filter_runs, filter_tasks, HistoryStatusFilter, TaskScopeFilter};
use super::*;

const LEGACY: &str = r#"{"dbpro.native.saved-tasks-v1":"{\"version\":1,\"tasks\":[{\"id\":\"00000000-0000-0000-0000-000000000001\",\"name\":\"old\",\"description\":\"\",\"connection_id\":\"c\",\"payload\":{\"type\":\"sql\",\"sql\":\"SELECT 1\"},\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\",\"last_run\":null}],\"runs\":[]}"}"#;

#[test]
fn legacy_tasks_are_imported_once_and_a_broken_file_is_not_overwritten() {
    let dir = std::env::temp_dir().join(format!("dbpro-tasks-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let legacy = dir.join("app.ron");
    std::fs::write(&legacy, LEGACY).unwrap();

    let imported = storage::load(&dir, Some(&legacy)).map(|(store, path)| (store.tasks.len(), path));
    // The second load must come from the new file, not from the legacy one.
    std::fs::remove_file(&legacy).unwrap();
    let reloaded = storage::load(&dir, Some(&legacy)).map(|(store, _)| store.tasks.len());
    std::fs::write(dir.join("saved-tasks.json"), "{broken").unwrap();
    let broken = storage::load(&dir, None).map(|_| ());
    std::fs::remove_dir_all(&dir).unwrap();

    let (count, _) = imported.unwrap();
    assert_eq!(count, 1);
    assert_eq!(reloaded, Ok(1));
    assert!(broken.is_err());
}

fn task(payload: SavedTaskPayload) -> SavedTask {
    let now = Utc::now();
    SavedTask {
        id: Uuid::new_v4(),
        name: "t".into(),
        description: String::new(),
        connection_id: "c".into(),
        payload,
        created_at: now,
        updated_at: now,
        last_run: None,
        schedule: None,
    }
}

fn connection_with_id(id: &str, driver: &str, readonly: bool) -> UiConnectionSummary {
    UiConnectionSummary {
        id: id.into(),
        name: id.into(),
        host: String::new(),
        port: 0,
        database: String::new(),
        username: String::new(),
        driver: driver.into(),
        ssl_mode: db_pro_protocol::UiSslMode::Disable,
        readonly,
        create_if_missing: false,
        mongo_uri: None,
        tags: Vec::new(),
        group: None,
        favorite: false,
        environment: Default::default(),
    }
}

fn connection(driver: &str, readonly: bool) -> UiConnectionSummary {
    connection_with_id("c", driver, readonly)
}

fn base_draft(kind: SavedTaskKind) -> TaskDraftData {
    TaskDraftData {
        parameters: Vec::new(),
        existing_id: None,
        created_at: None,
        last_run: None,
        existing_schedule: None,
        kind,
        name: "Daily check".into(),
        description: "Verify row counts".into(),
        connection_id: "conn-1".into(),
        sql: "SELECT 1".into(),
        export_table: "public.users".into(),
        export_format: "csv".into(),
        backup_path: "/tmp/backup.dump".into(),
        backup_custom_format: true,
        maintenance_op: "analyze".into(),
        maintenance_target: "public.users".into(),
        schedule_enabled: false,
        schedule_minutes_raw: "5".into(),
        schedule_allow_destructive: false,
        missed_run_policy: MissedRunPolicy::SkipMissed,
    }
}

#[test]
fn a_task_binds_its_saved_parameter_values() {
    let parameterized = |value: &str| {
        task(SavedTaskPayload::Sql {
            sql: "SELECT * FROM t WHERE id = :id".into(),
            parameters: vec![ParameterDefault {
                name: ":id".into(),
                value: value.into(),
                kind: ParameterValueKind::Number,
            }],
        })
    };
    let postgres = connection("PostgreSQL", false);

    assert_eq!(
        plan::plan(&parameterized("7"), &postgres),
        Ok(plan::Action::Bound {
            sql: "SELECT * FROM t WHERE id = $1".into(),
            params: vec![QueryParam::Int64(7)],
        })
    );
    assert!(plan::plan(&parameterized(""), &postgres).is_err());
}

#[test]
fn plans_quote_names_and_refuse_what_cannot_run() {
    let sqlite = connection("SQLite", false);
    let sql = |text: &str| {
        task(SavedTaskPayload::Sql {
            sql: text.into(),
            parameters: Vec::new(),
        })
    };
    assert!(plan::plan(&sql("SELECT 1"), &sqlite).is_ok());
    assert!(plan::plan(&sql("SELECT :id"), &sqlite).is_err());
    assert_eq!(plan::warning(&sql("SELECT 1"), "SQLite"), None);
    assert!(plan::warning(&sql("DELETE FROM t"), "SQLite").is_some());

    let export = task(SavedTaskPayload::Export {
        table: Some("main.a\"b".into()),
        format: "CSV".into(),
    });
    assert_eq!(
        plan::plan(&export, &sqlite),
        Ok(plan::Action::Export {
            sql: "SELECT * FROM \"main\".\"a\"\"b\" LIMIT 1001".into(),
            format: "csv",
        })
    );

    let vacuum = |target: Option<&str>| {
        task(SavedTaskPayload::Maintenance {
            operation: "vacuum".into(),
            target: target.map(str::to_owned),
        })
    };
    assert!(plan::plan(&vacuum(None), &sqlite).is_ok());
    assert!(plan::plan(&vacuum(Some("t")), &sqlite).is_err());
    assert!(plan::plan(&vacuum(None), &connection("SQLite", true)).is_err());
    assert!(plan::plan(&vacuum(None), &connection("MySQL", false)).is_err());
}

#[test]
fn mysql_and_mariadb_saved_exports_escape_backticks() {
    let export = task(SavedTaskPayload::Export {
        table: Some("sales.order`items".into()),
        format: "csv".into(),
    });
    for driver in ["MySQL", "MariaDB"] {
        assert_eq!(
            plan::plan(&export, &connection(driver, false)),
            Ok(plan::Action::Export {
                sql: "SELECT * FROM `sales`.`order``items` LIMIT 1001".into(),
                format: "csv",
            })
        );
    }
}

#[test]
fn editor_builds_and_edits_all_payload_types_and_enforces_validation() {
    let t0 = Utc.with_ymd_and_hms(2026, 6, 1, 10, 0, 0).unwrap();
    let t1 = t0 + ChronoDuration::minutes(10);

    let created = build_saved_task(base_draft(SavedTaskKind::Sql), t0).unwrap();
    assert_eq!(created.name, "Daily check");
    assert_eq!(created.created_at, t0);
    assert_eq!(created.updated_at, t0);

    // Edit & rename preserves id and created_at, updates updated_at and payload.
    let mut edit_draft = base_draft(SavedTaskKind::Export);
    edit_draft.existing_id = Some(created.id);
    edit_draft.created_at = Some(created.created_at);
    edit_draft.name = "Renamed export".into();
    edit_draft.export_format = "json".into();
    let edited = build_saved_task(edit_draft, t1).unwrap();
    assert_eq!(edited.id, created.id);
    assert_eq!(edited.name, "Renamed export");
    assert_eq!(edited.created_at, t0);
    assert_eq!(edited.updated_at, t1);
    assert_eq!(
        edited.payload,
        SavedTaskPayload::Export {
            table: Some("public.users".into()),
            format: "json".into(),
        }
    );

    let backup = build_saved_task(base_draft(SavedTaskKind::Backup), t0).unwrap();
    assert_eq!(
        backup.payload,
        SavedTaskPayload::Backup {
            output_path: "/tmp/backup.dump".into(),
            custom_format: true,
        }
    );

    let maint = build_saved_task(base_draft(SavedTaskKind::Maintenance), t0).unwrap();
    assert_eq!(
        maint.payload,
        SavedTaskPayload::Maintenance {
            operation: "analyze".into(),
            target: Some("public.users".into()),
        }
    );

    // Validation guards: empty name, secrets, destructive schedule opt-in.
    let mut empty_name = base_draft(SavedTaskKind::Sql);
    empty_name.name = "   ".into();
    assert!(build_saved_task(empty_name, t0).is_err());

    let mut secret_sql = base_draft(SavedTaskKind::Sql);
    secret_sql.sql = "CREATE ROLE alice PASSWORD 'hunter2'".into();
    assert!(build_saved_task(secret_sql, t0).is_err());

    let mut destructive_sched = base_draft(SavedTaskKind::Sql);
    destructive_sched.sql = "DELETE FROM sessions".into();
    destructive_sched.schedule_enabled = true;
    assert!(build_saved_task(destructive_sched, t0).is_err());

    let mut allowed_destructive_sched = base_draft(SavedTaskKind::Sql);
    allowed_destructive_sched.sql = "DELETE FROM sessions".into();
    allowed_destructive_sched.schedule_enabled = true;
    allowed_destructive_sched.schedule_allow_destructive = true;
    let scheduled = build_saved_task(allowed_destructive_sched, t0).unwrap();
    assert!(scheduled.schedule.unwrap().enabled);
}

#[test]
fn scheduler_cadence_clamps_between_50ms_and_300s_and_extracts_due_tasks() {
    let now = Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap();
    let mut store = SavedTaskStore::new();

    // Idle store caps at 300s.
    assert_eq!(
        scheduler::next_scheduler_delay(&store, false, now),
        Duration::from_secs(300)
    );
    // In-flight work keeps 50ms floor.
    assert_eq!(
        scheduler::next_scheduler_delay(&store, true, now),
        Duration::from_millis(50)
    );

    let t1 = task(SavedTaskPayload::Sql {
        sql: "SELECT 1".into(),
        parameters: Vec::new(),
    });
    let t1_id = t1.id;
    store.upsert(t1).unwrap();

    scheduler::enable_schedule(&mut store, t1_id, 5, false, now).unwrap();
    // 5 minutes (300s) away -> capped at 300s.
    assert_eq!(
        scheduler::next_scheduler_delay(&store, false, now),
        Duration::from_secs(300)
    );
    // 10 seconds before deadline -> exact 10s delay.
    assert_eq!(
        scheduler::next_scheduler_delay(&store, false, now + ChronoDuration::seconds(290)),
        Duration::from_secs(10)
    );
    // At deadline -> 50ms floor, and take_due_tasks returns the task once.
    let due_time = now + ChronoDuration::minutes(5);
    assert_eq!(
        scheduler::next_scheduler_delay(&store, false, due_time),
        Duration::from_millis(50)
    );
    let due = scheduler::take_due_tasks(&mut store, due_time);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].id, t1_id);
    // Immediate second poll does not duplicate the slot.
    assert!(scheduler::take_due_tasks(&mut store, due_time).is_empty());

    // Disable pauses schedule without deleting it.
    scheduler::disable_schedule(&mut store, t1_id).unwrap();
    assert!(!store.tasks[0].schedule.as_ref().unwrap().enabled);
    assert_eq!(
        scheduler::next_scheduler_delay(&store, false, due_time + ChronoDuration::minutes(10)),
        Duration::from_secs(300)
    );
}

#[test]
fn saved_tasks_entity_exposes_scheduler_api_and_records_scheduled_triggers() {
    let dir = std::env::temp_dir().join(format!("dbpro-sched-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    let (bridge, _cmd_rx, _evt_tx) = TaskBridge::with_channels();
    let mut tasks = SavedTasks::new(bridge.sender());
    tasks.load(&dir);

    let now = Utc.with_ymd_and_hms(2026, 6, 1, 14, 0, 0).unwrap();
    let mut t = task(SavedTaskPayload::Sql {
        sql: "SELECT 42".into(),
        parameters: Vec::new(),
    });
    let mut sched = TaskSchedule::every_secs(60);
    sched.next_run_at = Some(now - ChronoDuration::seconds(1));
    t.schedule = Some(sched);
    tasks.store.upsert(t.clone()).unwrap();

    assert_eq!(tasks.next_scheduler_delay(now), Duration::from_millis(50));
    let due = tasks.take_due_tasks(now);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].id, t.id);
    assert_eq!(scheduler::trigger_for_task(&due[0]), SavedTaskRunTrigger::Scheduled);

    // Simulate an asynchronous run finishing with Scheduled trigger.
    let req_id = bridge.sender().next_request_id();
    tasks.pending.insert(
        req_id,
        PendingRun {
            task_id: t.id,
            connection_id: "c".into(),
            started_at: now,
            trigger: SavedTaskRunTrigger::Scheduled,
            export: None,
        },
    );
    assert!(!tasks.on_task_finished(bridge.sender().next_request_id(), Ok("another view's query".into())));
    assert!(tasks.on_task_finished(req_id, Ok("1 statement(s) finished".into())));
    assert_eq!(tasks.store().runs.len(), 1);
    assert_eq!(tasks.store().runs[0].trigger, SavedTaskRunTrigger::Scheduled);
    assert_eq!(tasks.store().runs[0].status, SavedTaskRunStatus::Success);
    assert_eq!(tasks.take_announcements().len(), 1);

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn filters_handle_orphaned_connections_and_run_history() {
    let mut t_active = task(SavedTaskPayload::Sql {
        sql: "SELECT 1".into(),
        parameters: Vec::new(),
    });
    t_active.connection_id = "active-conn".into();

    let mut t_orphan = task(SavedTaskPayload::Sql {
        sql: "SELECT 2".into(),
        parameters: Vec::new(),
    });
    t_orphan.connection_id = "deleted-conn".into();

    let all = vec![t_active.clone(), t_orphan.clone()];
    let live_ids = ["active-conn"];
    let is_orphaned = |t: &SavedTask| !live_ids.contains(&t.connection_id.as_str());

    assert_eq!(
        filter_tasks(&all, TaskScopeFilter::All, "active-conn", is_orphaned).len(),
        2
    );
    let active_only = filter_tasks(&all, TaskScopeFilter::ActiveConnection, "active-conn", is_orphaned);
    assert_eq!(active_only.len(), 1);
    assert_eq!(active_only[0].id, t_active.id);
    let orphaned_only = filter_tasks(&all, TaskScopeFilter::Orphaned, "active-conn", is_orphaned);
    assert_eq!(orphaned_only.len(), 1);
    assert_eq!(orphaned_only[0].id, t_orphan.id);

    let now = Utc::now();
    let runs = vec![
        SavedTaskRun {
            id: Uuid::new_v4(),
            task_id: t_active.id,
            status: SavedTaskRunStatus::Success,
            started_at: now,
            finished_at: now,
            duration_ms: 12,
            message: "ok".into(),
            trigger: SavedTaskRunTrigger::Manual,
        },
        SavedTaskRun {
            id: Uuid::new_v4(),
            task_id: t_orphan.id,
            status: SavedTaskRunStatus::Failed,
            started_at: now,
            finished_at: now,
            duration_ms: 4,
            message: "missing connection".into(),
            trigger: SavedTaskRunTrigger::Scheduled,
        },
    ];
    assert_eq!(filter_runs(&runs, None, HistoryStatusFilter::All).len(), 2);
    assert_eq!(filter_runs(&runs, Some(t_orphan.id), HistoryStatusFilter::All).len(), 1);
    assert_eq!(filter_runs(&runs, None, HistoryStatusFilter::Success).len(), 1);
    assert_eq!(filter_runs(&runs, None, HistoryStatusFilter::Failed).len(), 1);

    // SavedTasks::is_orphaned waits until connections_loaded is true.
    let (bridge, _cmd_rx, _evt_tx) = TaskBridge::with_channels();
    let mut manager = SavedTasks::new(bridge.sender());
    assert!(!manager.is_orphaned(&t_orphan));
    manager.connections = vec![connection_with_id("active-conn", "SQLite", false)];
    manager.connections_loaded = true;
    assert!(!manager.is_orphaned(&t_active));
    assert!(manager.is_orphaned(&t_orphan));
}

#[test]
fn schedule_pill_formats_active_due_and_paused_states() {
    let now = Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap();
    let mut sched = scheduler::build_schedule(5, false, MissedRunPolicy::SkipMissed, now).unwrap();
    assert_eq!(
        scheduler::format_schedule_pill(&sched, now + ChronoDuration::seconds(70)),
        "Every 5m · Next in 4m"
    );
    assert_eq!(
        scheduler::format_schedule_pill(&sched, now + ChronoDuration::minutes(5)),
        "Every 5m · Due now"
    );
    sched.enabled = false;
    assert_eq!(scheduler::format_schedule_pill(&sched, now), "Paused · Every 5m");
}

#[test]
fn take_due_tasks_noop_when_store_not_loaded_and_tx_checks_target_connection() {
    let now = Utc.with_ymd_and_hms(2026, 6, 1, 14, 0, 0).unwrap();
    let (bridge, _cmd_rx, _evt_tx) = TaskBridge::with_channels();
    let mut tasks = SavedTasks::new(bridge.sender());

    let mut t = task(SavedTaskPayload::Sql {
        sql: "SELECT 1".into(),
        parameters: Vec::new(),
    });
    let mut sched = TaskSchedule::every_secs(60);
    sched.next_run_at = Some(now - ChronoDuration::seconds(1));
    t.schedule = Some(sched);
    tasks.store.upsert(t.clone()).unwrap();

    // Store path is None -> must not extract or mutate in-memory schedule state.
    assert!(tasks.take_due_tasks(now).is_empty());
    assert!(tasks.store.tasks[0]
        .schedule
        .as_ref()
        .unwrap()
        .last_scheduled_at
        .is_none());

    // Per-connection TX check: active connection A vs target connection B.
    let mut blocked = std::collections::HashSet::new();
    blocked.insert("conn-b".to_owned());
    tasks.set_blocked_connections(blocked);

    // Viewing conn-a (no TX) and running a task for conn-b (TX open) -> blocked.
    assert!(super::view::connection_holds_transaction(
        "conn-b", "conn-a", false, &tasks
    ));
    // Viewing conn-a (TX open) and running a task for conn-c (no TX) -> allowed.
    assert!(!super::view::connection_holds_transaction(
        "conn-c", "conn-a", true, &tasks
    ));
    // Viewing conn-a (TX open) and running a task for conn-a -> blocked.
    assert!(super::view::connection_holds_transaction(
        "conn-a", "conn-a", true, &tasks
    ));
}

#[test]
fn an_export_cut_at_the_row_cap_says_so() {
    let rows = export::EXPORT_ROWS as usize + 1;
    let output = db_pro_protocol::UiQueryExecutionOutput {
        statements: vec![db_pro_protocol::UiStatementOutput {
            statement_index: 0,
            affected_rows: None,
            message: None,
            duration_ms: 1,
            result_set: Some(db_pro_protocol::UiQueryResult {
                columns: vec![db_pro_protocol::UiColumn {
                    name: "id".into(),
                    data_type: "integer".into(),
                    nullable: false,
                }],
                rows: vec![vec![db_pro_protocol::UiCell::Number("1".into())]; rows],
                row_count: rows as u64,
                duration_ms: 1,
            }),
            error: None,
        }],
        total_duration_ms: 1,
    };
    let path = std::env::temp_dir().join(format!("db-pro-export-cap-{}.csv", std::process::id()));
    let message = export::write(&path, "csv", &output).expect("export written");
    let body = std::fs::read_to_string(&path).expect("export file");
    std::fs::remove_file(&path).ok();
    assert_eq!(
        body.lines().count(),
        export::EXPORT_ROWS as usize + 1,
        "header plus the capped rows"
    );
    assert!(message.contains("only the first 1000 rows"), "{message}");
}
