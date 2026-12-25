use super::*;

fn object<'a>(driver: &'a str, schema: &'a str, name: &'a str) -> SqlObjectRef<'a> {
    SqlObjectRef { driver, schema, name }
}

#[test]
fn drops_quote_names_and_add_cascade_only_on_postgres() {
    let pg = object("postgres", "public", "Or\"ders");
    assert_eq!(
        drop_object_sql(pg, DropTarget::Table, true).unwrap(),
        "DROP TABLE \"public\".\"Or\"\"ders\" CASCADE;"
    );
    let sqlite = object("sqlite", "main", "orders");
    assert_eq!(
        drop_object_sql(sqlite, DropTarget::Table, true).unwrap(),
        "DROP TABLE \"main\".\"orders\";"
    );
    assert_eq!(
        drop_object_sql(pg, DropTarget::Column("total"), false).unwrap(),
        "ALTER TABLE \"public\".\"Or\"\"ders\" DROP COLUMN \"total\";"
    );
}

#[test]
fn schemas_can_only_be_dropped_where_the_engine_has_them() {
    let sql = drop_object_sql(object("postgres", "", "app"), DropTarget::Schema, true).unwrap();
    assert_eq!(sql, "DROP SCHEMA \"app\" CASCADE;");
    assert!(drop_object_sql(object("sqlite", "", "main"), DropTarget::Schema, false).is_err());
}

#[test]
fn view_drops_follow_the_relation_kind() {
    let view = object("postgres", "public", "daily");
    for (kind, keyword) in [
        (RelationKind::View, "DROP VIEW"),
        (RelationKind::MaterializedView, "DROP MATERIALIZED VIEW"),
        (RelationKind::ForeignTable, "DROP FOREIGN TABLE"),
    ] {
        let sql = drop_object_sql(view, DropTarget::View(kind), false).unwrap();
        assert_eq!(sql, format!("{keyword} \"public\".\"daily\";"));
    }
}

#[test]
fn routine_drops_name_the_overload_and_triggers_name_their_table_on_postgres() {
    let routine = DropTarget::Routine {
        routine_type: "FUNCTION",
        identity_arguments: "a integer, b text",
    };
    assert_eq!(
        drop_object_sql(object("postgres", "public", "calc"), routine, false).unwrap(),
        "DROP FUNCTION \"public\".\"calc\"(a integer, b text);"
    );
    let trigger = DropTarget::Trigger { table: "orders" };
    assert_eq!(
        drop_object_sql(object("postgres", "public", "audit"), trigger, false).unwrap(),
        "DROP TRIGGER \"audit\" ON \"public\".\"orders\";"
    );
    assert_eq!(
        drop_object_sql(object("sqlite", "main", "audit"), trigger, false).unwrap(),
        "DROP TRIGGER \"main\".\"audit\";"
    );
}

#[test]
fn edited_views_replace_the_existing_one() {
    let pg = object("postgres", "public", "daily");
    let replace = edit_view_sql(pg, RelationKind::View, " SELECT 1;").unwrap();
    assert_eq!(replace, "CREATE OR REPLACE VIEW \"public\".\"daily\" AS\nSELECT 1;");
    let materialized = edit_view_sql(pg, RelationKind::MaterializedView, "SELECT 1").unwrap();
    assert!(materialized.starts_with("DROP MATERIALIZED VIEW \"public\".\"daily\";"));
    assert!(edit_view_sql(pg, RelationKind::ForeignTable, "server=x").is_err());
    assert!(edit_view_sql(pg, RelationKind::View, " ").is_err());

    let sqlite = object("sqlite", "main", "daily");
    let recreated = edit_view_sql(sqlite, RelationKind::View, "CREATE VIEW daily AS SELECT 1").unwrap();
    assert_eq!(
        recreated,
        "DROP VIEW \"main\".\"daily\";\n\nCREATE VIEW daily AS SELECT 1;"
    );
    let sqlserver = object("SQL Server", "dbo", "daily");
    let altered = edit_view_sql(sqlserver, RelationKind::View, "create view dbo.daily AS SELECT 1").unwrap();
    assert_eq!(altered, "CREATE OR ALTER VIEW dbo.daily AS SELECT 1;");
}

#[test]
fn column_edits_are_refused_on_sqlite() {
    let reason = alter_column_sql(object("sqlite", "main", "orders"), "total", "INTEGER").unwrap_err();
    assert!(reason.contains("cannot change"));
    let sql = alter_column_sql(object("postgres", "public", "orders"), "total", "integer").unwrap();
    assert!(sql.starts_with("ALTER TABLE \"public\".\"orders\" ALTER COLUMN \"total\" TYPE integer;"));
}

#[test]
fn index_templates_qualify_the_side_each_engine_accepts() {
    assert_eq!(
        create_index_sql(object("sqlite", "main", "orders"), "total"),
        "CREATE INDEX \"main\".\"idx_orders_total\" ON \"orders\" (\"total\");"
    );
    assert_eq!(
        create_index_sql(object("postgres", "public", "orders"), "total"),
        "CREATE INDEX \"idx_orders_total\" ON \"public\".\"orders\" (\"total\");"
    );
}

#[test]
fn column_stats_group_postgres_json_as_text() {
    let table = object("postgres", "public", "orders");
    assert!(column_stats_sql(table, "payload", "json").contains("GROUP BY \"payload\"::text"));
    assert!(column_stats_sql(table, "status", "text").contains("GROUP BY \"status\"\n"));
}

#[test]
fn calls_ask_only_for_required_inputs() {
    let argument = |name, mode, has_default| RoutineArgument {
        name,
        mode,
        has_default,
    };
    let arguments = [
        argument("order_id", "IN", false),
        argument("", "", false),
        argument("total", "OUT", false),
        argument("note", "IN", true),
    ];
    let routine = object("postgres", "public", "calc");
    assert_eq!(
        call_routine_sql(routine, "FUNCTION", &arguments),
        "SELECT * FROM \"public\".\"calc\"(:order_id, :arg2);"
    );
    assert_eq!(
        call_routine_sql(routine, "PROCEDURE", &arguments),
        "CALL \"public\".\"calc\"(:order_id, :arg2, NULL);"
    );
}

#[test]
fn duplicated_routines_get_a_new_name_and_never_replace() {
    let routine = object("postgres", "public", "calc");
    let definition =
        "CREATE OR REPLACE FUNCTION public.calc(a integer)\n RETURNS integer\n LANGUAGE sql\nAS $$ SELECT calc(1) $$";
    assert_eq!(
        duplicate_routine_sql(routine, definition).unwrap(),
        "CREATE FUNCTION \"public\".\"calc_copy\"(a integer)\n RETURNS integer\n LANGUAGE sql\nAS $$ SELECT calc(1) $$;"
    );
    let quoted = "CREATE OR REPLACE PROCEDURE public.\"od(d\"(a integer) LANGUAGE sql AS $$ $$";
    assert!(duplicate_routine_sql(object("postgres", "public", "od(d"), quoted)
        .unwrap()
        .starts_with("CREATE PROCEDURE \"public\".\"od(d_copy\"(a integer)"));
    assert!(duplicate_routine_sql(routine, "BEGIN RETURN 1; END").is_err());
}

#[test]
fn functions_are_refused_where_the_engine_stores_none() {
    assert!(new_function_sql("sqlite", "main").is_err());
    assert!(new_function_sql("postgres", "public").unwrap().contains("plpgsql"));
}
