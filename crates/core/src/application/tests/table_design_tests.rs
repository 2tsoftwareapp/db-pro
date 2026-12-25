use super::*;
use crate::domain::connection::DriverType;
use crate::domain::table_properties::{
    ColumnSpec, ConstraintKind, ConstraintSpec, ForeignKeySpec, GrantSpec, IndexSpec, PolicySpec, RowSecurity,
    TriggerMode, TriggerSpec,
};

fn target(driver: DriverType) -> DesignTarget {
    DesignTarget {
        driver,
        schema: "shop".into(),
        table: "orders".into(),
        columns: vec!["id".into(), "status".into(), "customer_id".into()],
    }
}

fn staged(change: TableChange) -> StagedChange {
    StagedChange {
        change,
        options: ChangeOptions::default(),
    }
}

fn postgres(change: TableChange) -> Result<DesignPlan, String> {
    plan_design(&target(DriverType::Postgres), &[staged(change)])
}

fn sqlite(change: TableChange) -> Result<DesignPlan, String> {
    plan_design(&target(DriverType::SQLite), &[staged(change)])
}

fn sql(change: TableChange) -> Vec<String> {
    postgres(change).expect("plan").transactional
}

fn status() -> ColumnSpec {
    ColumnSpec {
        name: "status".into(),
        data_type: "text".into(),
        nullable: true,
        default: Some("'new'::text".into()),
        ..ColumnSpec::default()
    }
}

fn alter_status(edit: impl FnOnce(&mut ColumnSpec)) -> TableChange {
    let mut to = status();
    edit(&mut to);
    TableChange::Column(ObjectChange::Alter { from: status(), to })
}

fn check() -> ConstraintSpec {
    ConstraintSpec {
        name: "positive".into(),
        kind: ConstraintKind::Check,
        expression: "id > 0".into(),
        validated: true,
        ..ConstraintSpec::default()
    }
}

fn alter_check(edit: impl FnOnce(&mut ConstraintSpec)) -> TableChange {
    let mut to = check();
    edit(&mut to);
    TableChange::Constraint(ObjectChange::Alter { from: check(), to })
}

fn foreign_key() -> ForeignKeySpec {
    ForeignKeySpec {
        name: "orders_customer_fk".into(),
        columns: vec!["customer_id".into()],
        ref_schema: "crm".into(),
        ref_table: "customers".into(),
        ref_columns: vec!["id".into()],
        on_delete: "cascade".into(),
        validated: true,
        ..ForeignKeySpec::default()
    }
}

fn index() -> IndexSpec {
    IndexSpec {
        name: "orders_status".into(),
        method: "btree".into(),
        keys: "status DESC".into(),
        ..IndexSpec::default()
    }
}

fn trigger() -> TriggerSpec {
    TriggerSpec {
        name: "touch".into(),
        timing: "BEFORE".into(),
        events: "INSERT OR UPDATE OF status".into(),
        for_each_row: true,
        action: "set_updated_at()".into(),
        ..TriggerSpec::default()
    }
}

fn policy() -> PolicySpec {
    PolicySpec {
        name: "own rows".into(),
        permissive: true,
        command: "ALL".into(),
        using_expr: Some("customer_id = 1".into()),
        ..PolicySpec::default()
    }
}

fn grant(privileges: &[&str], grantable: bool) -> GrantSpec {
    GrantSpec {
        role: "app user".into(),
        privileges: privileges.iter().map(|&name| name.into()).collect(),
        grantable,
    }
}

#[test]
fn a_new_column_carries_type_default_and_comment() {
    let column = ColumnSpec {
        name: "note\"s".into(),
        data_type: "numeric(10, 2)".into(),
        default: Some("0".into()),
        comment: Some("it's".into()),
        ..ColumnSpec::default()
    };
    assert_eq!(
        sql(TableChange::Column(ObjectChange::Create(column))),
        [
            "ALTER TABLE \"shop\".\"orders\" ADD COLUMN \"note\"\"s\" numeric(10, 2) DEFAULT 0 NOT NULL",
            "COMMENT ON COLUMN \"shop\".\"orders\".\"note\"\"s\" IS 'it''s'",
        ]
    );
}

#[test]
fn a_type_change_lifts_the_default_and_uses_the_new_name() {
    let mut change = staged(alter_status(|column| {
        column.name = "state".into();
        column.data_type = "order_state".into();
        column.nullable = false;
    }));
    change.options.using = Some("status::order_state".into());
    let plan = plan_design(&target(DriverType::Postgres), &[change]).expect("plan");
    assert_eq!(
        plan.transactional,
        [
            "ALTER TABLE \"shop\".\"orders\" RENAME COLUMN \"status\" TO \"state\"",
            "ALTER TABLE \"shop\".\"orders\" ALTER COLUMN \"state\" DROP DEFAULT",
            "ALTER TABLE \"shop\".\"orders\" ALTER COLUMN \"state\" TYPE order_state USING status::order_state",
            "ALTER TABLE \"shop\".\"orders\" ALTER COLUMN \"state\" SET NOT NULL",
            "ALTER TABLE \"shop\".\"orders\" ALTER COLUMN \"state\" SET DEFAULT 'new'::text",
        ]
    );
}

#[test]
fn removing_a_default_only_drops_it() {
    assert_eq!(
        sql(alter_status(|column| column.default = None)),
        ["ALTER TABLE \"shop\".\"orders\" ALTER COLUMN \"status\" DROP DEFAULT"]
    );
}

#[test]
fn an_unchanged_object_needs_no_sql() {
    assert!(postgres(alter_status(|_| {})).expect("plan").is_empty());
    assert!(postgres(alter_check(|_| {})).expect("plan").is_empty());
}

#[test]
fn text_that_would_add_another_action_is_refused() {
    for data_type in ["int, DROP COLUMN id", "int; DROP TABLE x", "int -- x", "int) (", ""] {
        let refused = postgres(alter_status(|column| column.data_type = data_type.into()));
        assert!(refused.is_err(), "{data_type}");
    }
}

#[test]
fn a_generation_expression_cannot_be_edited() {
    let from = ColumnSpec {
        generated: true,
        ..status()
    };
    let to = ColumnSpec {
        default: Some("'x'".into()),
        ..from.clone()
    };
    assert!(postgres(TableChange::Column(ObjectChange::Alter { from, to })).is_err());
}

#[test]
fn sqlite_renames_columns_but_does_not_retype_them() {
    let plan = sqlite(alter_status(|column| column.name = "state".into())).expect("plan");
    assert_eq!(
        plan.transactional,
        ["ALTER TABLE \"shop\".\"orders\" RENAME COLUMN \"status\" TO \"state\""]
    );
    assert!(sqlite(alter_status(|column| column.data_type = "integer".into())).is_err());
}

#[test]
fn sqlite_refuses_a_required_column_without_a_default() {
    let column = ColumnSpec {
        name: "x".into(),
        data_type: "text".into(),
        ..ColumnSpec::default()
    };
    assert!(sqlite(TableChange::Column(ObjectChange::Create(column))).is_err());
}

#[test]
fn a_constraint_is_renamed_and_validated_in_place() {
    let from = ConstraintSpec {
        validated: false,
        ..check()
    };
    let to = ConstraintSpec {
        name: "id_positive".into(),
        ..check()
    };
    assert_eq!(
        sql(TableChange::Constraint(ObjectChange::Alter { from, to })),
        [
            "ALTER TABLE \"shop\".\"orders\" RENAME CONSTRAINT \"positive\" TO \"id_positive\"",
            "ALTER TABLE \"shop\".\"orders\" VALIDATE CONSTRAINT \"id_positive\"",
        ]
    );
}

#[test]
fn a_new_expression_replaces_the_constraint() {
    assert_eq!(
        sql(alter_check(|check| check.expression = "id > 1".into())),
        [
            "ALTER TABLE \"shop\".\"orders\" DROP CONSTRAINT \"positive\"",
            "ALTER TABLE \"shop\".\"orders\" ADD CONSTRAINT \"positive\" CHECK (id > 1)",
        ]
    );
}

#[test]
fn keys_only_accept_columns_of_the_table() {
    let key = |columns: &[&str]| {
        TableChange::Constraint(ObjectChange::Create(ConstraintSpec {
            name: "k".into(),
            kind: ConstraintKind::Unique,
            columns: columns.iter().map(|&name| name.into()).collect(),
            validated: true,
            ..ConstraintSpec::default()
        }))
    };
    assert_eq!(
        sql(key(&["id", "status"])),
        ["ALTER TABLE \"shop\".\"orders\" ADD CONSTRAINT \"k\" UNIQUE (\"id\", \"status\")"]
    );
    for columns in [&["missing"][..], &["id", "id"], &[]] {
        assert!(postgres(key(columns)).is_err(), "{columns:?}");
    }
}

#[test]
fn a_foreign_key_names_both_sides_and_its_actions() {
    let spec = ForeignKeySpec {
        deferrable: true,
        initially_deferred: true,
        validated: false,
        ..foreign_key()
    };
    assert_eq!(
        sql(TableChange::ForeignKey(ObjectChange::Create(spec))),
        [
            "ALTER TABLE \"shop\".\"orders\" ADD CONSTRAINT \"orders_customer_fk\" FOREIGN KEY (\"customer_id\") \
          REFERENCES \"crm\".\"customers\" (\"id\") ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED NOT VALID"
        ]
    );
    let odd_action = ForeignKeySpec {
        on_delete: "CASCADE, DROP COLUMN id".into(),
        ..foreign_key()
    };
    assert!(postgres(TableChange::ForeignKey(ObjectChange::Create(odd_action))).is_err());
}

#[test]
fn constraints_are_read_only_on_sqlite_and_structure_on_mysql() {
    assert!(sqlite(TableChange::Constraint(ObjectChange::Drop(check()))).is_err());
    let mysql = plan_design(
        &target(DriverType::Mysql),
        &[staged(TableChange::Index(ObjectChange::Drop(index())))],
    );
    assert!(mysql.is_err());
}

#[test]
fn an_index_definition_differs_per_engine() {
    let change = || {
        TableChange::Index(ObjectChange::Create(IndexSpec {
            unique: true,
            predicate: Some("id > 0".into()),
            ..index()
        }))
    };
    assert_eq!(
        sql(change()),
        ["CREATE UNIQUE INDEX \"orders_status\" ON \"shop\".\"orders\" USING btree (status DESC) WHERE id > 0"]
    );
    assert_eq!(
        sqlite(change()).expect("plan").transactional,
        ["CREATE UNIQUE INDEX \"shop\".\"orders_status\" ON \"orders\" (status DESC) WHERE id > 0"]
    );
}

#[test]
fn a_concurrent_edit_builds_the_new_index_before_dropping_the_old() {
    let to = IndexSpec {
        keys: "id".into(),
        comment: Some("fast".into()),
        ..index()
    };
    let mut change = staged(TableChange::Index(ObjectChange::Alter { from: index(), to }));
    change.options.concurrently = true;
    let plan = plan_design(&target(DriverType::Postgres), &[change]).expect("plan");
    assert!(plan.transactional.is_empty());
    assert_eq!(
        plan.standalone,
        [
            "CREATE INDEX CONCURRENTLY \"orders_status_new\" ON \"shop\".\"orders\" USING btree (id)",
            "DROP INDEX CONCURRENTLY IF EXISTS \"shop\".\"orders_status\"",
            "ALTER INDEX \"shop\".\"orders_status_new\" RENAME TO \"orders_status\"",
            "COMMENT ON INDEX \"shop\".\"orders_status\" IS 'fast'",
        ]
    );
    assert_eq!(plan.notes.len(), 1);
}

#[test]
fn an_index_rename_never_rebuilds_it() {
    let to = IndexSpec {
        name: "by_status".into(),
        ..index()
    };
    assert_eq!(
        sql(TableChange::Index(ObjectChange::Alter { from: index(), to })),
        ["ALTER INDEX \"shop\".\"orders_status\" RENAME TO \"by_status\""]
    );
}

#[test]
fn a_trigger_quotes_its_columns_and_restores_its_mode() {
    let to = TriggerSpec {
        condition: Some("new.id > 0".into()),
        mode: TriggerMode::Disabled,
        ..trigger()
    };
    let from = trigger();
    assert_eq!(
        sql(TableChange::Trigger(ObjectChange::Alter { from, to })),
        [
            "DROP TRIGGER \"touch\" ON \"shop\".\"orders\"",
            "CREATE TRIGGER \"touch\" BEFORE INSERT OR UPDATE OF \"status\" ON \"shop\".\"orders\" FOR EACH ROW \
             WHEN (new.id > 0) EXECUTE FUNCTION set_updated_at()",
            "ALTER TABLE \"shop\".\"orders\" DISABLE TRIGGER \"touch\"",
        ]
    );
}

#[test]
fn disabling_a_trigger_does_not_recreate_it() {
    let to = TriggerSpec {
        mode: TriggerMode::Disabled,
        ..trigger()
    };
    let from = trigger();
    assert_eq!(
        sql(TableChange::Trigger(ObjectChange::Alter { from, to })),
        ["ALTER TABLE \"shop\".\"orders\" DISABLE TRIGGER \"touch\""]
    );
}

#[test]
fn trigger_events_are_checked() {
    for events in [
        "MERGE",
        "UPDATE OF",
        "UPDATE OF missing",
        "UPDATE OF tên",
        "UPDATE OF 名",
        "INSERT ON x",
        "DELETE OR",
        "INSERT OF id",
    ] {
        let spec = TriggerSpec {
            events: events.into(),
            ..trigger()
        };
        assert!(
            postgres(TableChange::Trigger(ObjectChange::Create(spec))).is_err(),
            "{events}"
        );
    }
}

#[test]
fn a_sqlite_trigger_keeps_its_body_in_one_statement() {
    let spec = TriggerSpec {
        events: "UPDATE".into(),
        action: "UPDATE orders SET status = 'x'; DELETE FROM log".into(),
        ..trigger()
    };
    assert_eq!(
        sqlite(TableChange::Trigger(ObjectChange::Create(spec)))
            .expect("plan")
            .transactional,
        [
            "CREATE TRIGGER \"shop\".\"touch\" BEFORE UPDATE ON \"orders\" FOR EACH ROW \
          BEGIN UPDATE orders SET status = 'x'; DELETE FROM log; END"
        ]
    );
}

#[test]
fn a_sqlite_trigger_body_cannot_smuggle_in_a_statement() {
    let spec = TriggerSpec {
        events: "UPDATE".into(),
        action: "SELECT 1; END; DROP TABLE orders; BEGIN SELECT 1".into(),
        ..trigger()
    };
    assert!(sqlite(TableChange::Trigger(ObjectChange::Create(spec))).is_err());
}

#[test]
fn a_policy_changes_its_body_before_its_name() {
    let to = PolicySpec {
        name: "mine".into(),
        roles: vec!["app".into()],
        ..policy()
    };
    assert_eq!(
        sql(TableChange::Policy(ObjectChange::Alter { from: policy(), to })),
        [
            "ALTER POLICY \"own rows\" ON \"shop\".\"orders\" TO \"app\" USING (customer_id = 1)",
            "ALTER POLICY \"own rows\" ON \"shop\".\"orders\" RENAME TO \"mine\"",
        ]
    );
}

#[test]
fn a_policy_for_another_command_is_created_again() {
    let to = PolicySpec {
        command: "SELECT".into(),
        ..policy()
    };
    assert_eq!(
        sql(TableChange::Policy(ObjectChange::Alter { from: policy(), to })),
        [
            "DROP POLICY \"own rows\" ON \"shop\".\"orders\"",
            "CREATE POLICY \"own rows\" ON \"shop\".\"orders\" AS PERMISSIVE FOR SELECT TO PUBLIC \
             USING (customer_id = 1)",
        ]
    );
}

#[test]
fn an_insert_policy_has_no_using_expression() {
    let spec = PolicySpec {
        command: "INSERT".into(),
        ..policy()
    };
    assert!(postgres(TableChange::Policy(ObjectChange::Create(spec))).is_err());
}

#[test]
fn an_altered_policy_takes_only_the_expressions_of_its_command() {
    let from = PolicySpec {
        command: "INSERT".into(),
        using_expr: None,
        ..policy()
    };
    let to = PolicySpec {
        using_expr: Some("customer_id = 1".into()),
        ..from.clone()
    };
    assert!(postgres(TableChange::Policy(ObjectChange::Alter { from, to })).is_err());
}

#[test]
fn trigger_events_may_be_spaced_freely() {
    let spec = TriggerSpec {
        events: "insert  or  update   of   id".into(),
        ..trigger()
    };
    let statements = sql(TableChange::Trigger(ObjectChange::Create(spec)));
    assert!(
        statements[0].contains("INSERT OR UPDATE OF \"id\" ON"),
        "{statements:?}"
    );
}

#[test]
fn a_grant_change_only_touches_the_difference() {
    let change = TableChange::Grant(ObjectChange::Alter {
        from: grant(&["SELECT", "INSERT"], true),
        to: grant(&["SELECT", "UPDATE"], false),
    });
    assert_eq!(
        sql(change),
        [
            "REVOKE INSERT ON TABLE \"shop\".\"orders\" FROM \"app user\"",
            "REVOKE GRANT OPTION FOR SELECT ON TABLE \"shop\".\"orders\" FROM \"app user\"",
            "GRANT UPDATE ON TABLE \"shop\".\"orders\" TO \"app user\"",
        ]
    );
}

#[test]
fn public_is_a_keyword_and_a_similar_role_is_not() {
    let grant_to = |role: &str| {
        let spec = GrantSpec {
            role: role.into(),
            ..grant(&["SELECT"], false)
        };
        sql(TableChange::Grant(ObjectChange::Create(spec))).remove(0)
    };
    assert!(grant_to("PUBLIC").ends_with("TO PUBLIC"));
    assert!(grant_to("Public").ends_with("TO \"Public\""));
}

#[test]
fn unknown_privileges_are_refused() {
    let change = TableChange::Grant(ObjectChange::Create(grant(&["SELECT ON x"], false)));
    assert!(postgres(change).is_err());
}

#[test]
fn row_security_changes_each_flag_on_its_own() {
    let change = TableChange::RowSecurity {
        from: RowSecurity::default(),
        to: RowSecurity {
            enabled: true,
            forced: true,
        },
    };
    assert_eq!(
        sql(change),
        [
            "ALTER TABLE \"shop\".\"orders\" ENABLE ROW LEVEL SECURITY",
            "ALTER TABLE \"shop\".\"orders\" FORCE ROW LEVEL SECURITY",
        ]
    );
}

#[test]
fn a_batch_runs_in_dependency_order() {
    let new_column = ColumnSpec {
        name: "region".into(),
        data_type: "text".into(),
        nullable: true,
        ..ColumnSpec::default()
    };
    let new_key = ConstraintSpec {
        name: "region_key".into(),
        kind: ConstraintKind::Unique,
        columns: vec!["region".into()],
        validated: true,
        ..ConstraintSpec::default()
    };
    let changes = [
        staged(TableChange::Constraint(ObjectChange::Create(new_key))),
        staged(TableChange::Column(ObjectChange::Drop(status()))),
        staged(TableChange::Column(ObjectChange::Create(new_column))),
        staged(TableChange::ForeignKey(ObjectChange::Drop(foreign_key()))),
    ];
    let plan = plan_design(&target(DriverType::Postgres), &changes).expect("plan");
    let verbs: Vec<_> = plan
        .transactional
        .iter()
        .map(|sql| sql["ALTER TABLE \"shop\".\"orders\" ".len()..].split(" \"").next())
        .collect();
    assert_eq!(
        verbs,
        [
            Some("DROP CONSTRAINT"),
            Some("ADD COLUMN"),
            Some("DROP COLUMN"),
            Some("ADD CONSTRAINT")
        ]
    );
    assert!(plan.destructive);
}

#[test]
fn analyze_quotes_the_table_and_needs_a_supported_engine() {
    let plan = plan_analyze(&target(DriverType::SQLite)).expect("plan");
    assert_eq!(plan.transactional, ["ANALYZE \"shop\".\"orders\""]);
    assert!(plan_analyze(&target(DriverType::Oracle)).is_err());
}

#[test]
fn an_error_names_the_change_it_belongs_to() {
    let spec = IndexSpec {
        keys: String::new(),
        ..index()
    };
    let error = postgres(TableChange::Index(ObjectChange::Create(spec))).expect_err("no keys");
    assert_eq!(error, "Index orders_status: The key list is required");
}
