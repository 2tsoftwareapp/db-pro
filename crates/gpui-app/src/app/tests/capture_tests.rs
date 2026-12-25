use super::*;

#[test]
fn parses_all_capture_states_and_aliases() {
    assert_eq!(CaptureState::parse("connections"), Some(CaptureState::Connections));
    assert_eq!(CaptureState::parse("notifications"), Some(CaptureState::Notifications));
    assert_eq!(
        CaptureState::parse("notifications_empty"),
        Some(CaptureState::NotificationsEmpty)
    );
    assert_eq!(
        CaptureState::parse("notifications_errors"),
        Some(CaptureState::NotificationsErrors)
    );
    assert_eq!(
        CaptureState::parse("connection_editor"),
        Some(CaptureState::ConnectionEditor)
    );
    assert_eq!(
        CaptureState::parse("connection-editor"),
        Some(CaptureState::ConnectionEditor)
    );
    assert_eq!(CaptureState::parse("query"), Some(CaptureState::Query));
    for raw in ["query_sidebar_expanded", "query-sidebar-expanded"] {
        assert_eq!(CaptureState::parse(raw), Some(CaptureState::QuerySidebarExpanded));
    }
    for raw in ["query_sidebar_empty", "Query-Sidebar-Empty"] {
        assert_eq!(CaptureState::parse(raw), Some(CaptureState::QuerySidebarEmpty));
    }
    assert_eq!(CaptureState::parse("query_chart"), Some(CaptureState::QueryChart));
    assert_eq!(CaptureState::parse("table_preview"), Some(CaptureState::TablePreview));
    assert_eq!(CaptureState::parse("table_tabs"), Some(CaptureState::TableTabs));
    assert_eq!(CaptureState::parse("mongodb"), Some(CaptureState::MongoDb));
    assert_eq!(
        CaptureState::parse("mongodb_loading"),
        Some(CaptureState::MongoDbLoading)
    );
    assert_eq!(CaptureState::parse("mongodb_error"), Some(CaptureState::MongoDbError));
    assert_eq!(CaptureState::parse("mongodb_empty"), Some(CaptureState::MongoDbEmpty));
    assert_eq!(
        CaptureState::parse("table_tabs_switch"),
        Some(CaptureState::TableTabsSwitch)
    );
    assert_eq!(CaptureState::parse("er_diagram"), Some(CaptureState::ErDiagram));
    for raw in ["er_diagram_inspector", "er-diagram-inspector"] {
        assert_eq!(CaptureState::parse(raw), Some(CaptureState::ErDiagramInspector));
    }
    for raw in ["er_diagram_entities", "er-diagram-entities"] {
        assert_eq!(CaptureState::parse(raw), Some(CaptureState::ErDiagramEntities));
    }
    assert_eq!(CaptureState::parse("saved_tasks"), Some(CaptureState::SavedTasks));
    assert_eq!(CaptureState::parse("settings"), Some(CaptureState::Settings));
    assert_eq!(
        CaptureState::parse("settings_plugins"),
        Some(CaptureState::SettingsPlugins)
    );
    assert_eq!(
        CaptureState::parse("settings-plugins"),
        Some(CaptureState::SettingsPlugins)
    );
    assert_eq!(CaptureState::parse("palette"), Some(CaptureState::Palette));
    assert_eq!(
        CaptureState::parse("palette_actions"),
        Some(CaptureState::PaletteActions)
    );
    assert_eq!(
        CaptureState::parse("palette-actions"),
        Some(CaptureState::PaletteActions)
    );
    assert_eq!(CaptureState::parse("files"), Some(CaptureState::Files));
    assert_eq!(CaptureState::parse("services"), Some(CaptureState::Services));
    assert_eq!(CaptureState::parse("agent"), Some(CaptureState::Agent));
    for raw in ["schema_compare", "schema-compare"] {
        assert_eq!(CaptureState::parse(raw), Some(CaptureState::SchemaCompare));
    }
    for raw in ["table_ddl", "table-ddl"] {
        assert_eq!(CaptureState::parse(raw), Some(CaptureState::TableDdl));
    }
    for raw in ["welcome_plugins", "welcome-plugins"] {
        assert_eq!(CaptureState::parse(raw), Some(CaptureState::WelcomePlugins));
    }
    assert_eq!(CaptureState::parse("unknown"), None);
}

#[test]
fn resolves_state_with_legacy_connection_form_fallback() {
    assert_eq!(resolve_capture_state(None, false), CaptureState::Connections);
    assert_eq!(resolve_capture_state(None, true), CaptureState::ConnectionEditor);
    assert_eq!(resolve_capture_state(Some("query"), true), CaptureState::Query);
    assert_eq!(
        resolve_capture_state(Some("invalid"), true),
        CaptureState::ConnectionEditor
    );
}

#[test]
fn sample_database_requirement_matches_workspace_views() {
    assert!(!CaptureState::Connections.needs_sample_database());
    assert!(!CaptureState::WelcomePlugins.needs_sample_database());
    assert!(!CaptureState::ConnectionEditor.needs_sample_database());
    assert!(!CaptureState::MongoDb.needs_sample_database());
    assert!(CaptureState::Query.needs_sample_database());
    assert!(CaptureState::QuerySidebarExpanded.needs_sample_database());
    assert!(CaptureState::QuerySidebarEmpty.needs_sample_database());
    assert!(CaptureState::QueryChart.needs_sample_database());
    assert!(CaptureState::Files.needs_sample_database());
    assert!(CaptureState::Services.needs_sample_database());
    assert!(CaptureState::Agent.needs_sample_database());
    assert!(CaptureState::SchemaCompare.needs_sample_database());
    assert!(CaptureState::TablePreview.needs_sample_database());
    assert!(CaptureState::TableDdl.needs_sample_database());
    assert!(CaptureState::TableTabs.needs_sample_database());
    assert!(CaptureState::TableTabsSwitch.needs_sample_database());
    assert!(CaptureState::ErDiagram.needs_sample_database());
    assert!(CaptureState::ErDiagramInspector.needs_sample_database());
    assert!(CaptureState::ErDiagramEntities.needs_sample_database());
    assert!(CaptureState::SavedTasks.needs_sample_database());
    assert!(CaptureState::Settings.needs_sample_database());
    assert!(CaptureState::SettingsPlugins.needs_sample_database());
    assert!(CaptureState::Palette.needs_sample_database());
    assert!(CaptureState::PaletteActions.needs_sample_database());
}

#[test]
fn named_connection_sample_sql_escapes_identifiers_and_falls_back_safely() {
    assert_eq!(quote_sql_identifier("public"), "\"public\"");
    assert_eq!(quote_sql_identifier("we\"ird"), "\"we\"\"ird\"");
    assert_eq!(
        build_named_connection_sample_sql(Some(("public".to_owned(), "jobs".to_owned()))),
        "SELECT * FROM \"public\".\"jobs\" LIMIT 25"
    );
    assert_eq!(
        build_named_connection_sample_sql(Some(("s\"1".to_owned(), "t\"2".to_owned()))),
        "SELECT * FROM \"s\"\"1\".\"t\"\"2\" LIMIT 25"
    );
    assert_eq!(
        build_named_connection_sample_sql(None),
        "SELECT table_schema, table_name, table_type FROM information_schema.tables WHERE table_schema = 'public' ORDER BY table_name LIMIT 25"
    );
}

#[test]
fn choose_capture_table_pair_resolves_named_and_sample_targets() {
    assert_eq!(
        choose_capture_table_pair(
            false,
            Some(("public".to_owned(), "jobs".to_owned())),
            Some(("public".to_owned(), "users".to_owned())),
            ("main", "orders"),
        ),
        ("main".to_owned(), "orders".to_owned())
    );
    assert_eq!(
        choose_capture_table_pair(
            true,
            Some(("public".to_owned(), "jobs".to_owned())),
            Some(("public".to_owned(), "users".to_owned())),
            ("main", "customers"),
        ),
        ("public".to_owned(), "users".to_owned())
    );
    assert_eq!(
        choose_capture_table_pair(
            true,
            Some(("public".to_owned(), "jobs".to_owned())),
            None,
            ("main", "customers"),
        ),
        ("public".to_owned(), "jobs".to_owned())
    );
    assert_eq!(
        choose_capture_table_pair(true, None, None, ("main", "orders")),
        ("main".to_owned(), "orders".to_owned())
    );
}

#[test]
fn delay_ms_parser_defaults_and_clamps() {
    assert_eq!(parse_delay_ms(None), DEFAULT_DELAY_MS);
    assert_eq!(parse_delay_ms(Some("")), DEFAULT_DELAY_MS);
    assert_eq!(parse_delay_ms(Some("0")), DEFAULT_DELAY_MS);
    assert_eq!(parse_delay_ms(Some("not-a-number")), DEFAULT_DELAY_MS);
    assert_eq!(parse_delay_ms(Some("10")), MIN_DELAY_MS);
    assert_eq!(parse_delay_ms(Some("1200")), 1200);
    assert_eq!(parse_delay_ms(Some("999999")), MAX_DELAY_MS);
}

#[test]
fn ensure_capture_sample_db_seeds_related_tables_and_runs_sample_query() {
    let temp_dir = std::env::temp_dir().join(format!("dbpro_capture_test_{}", uuid::Uuid::new_v4()));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");

    let (count, top_name) = rt.block_on(async {
        let db_runtime = DbProRuntime::new(&temp_dir).await.expect("init runtime");
        let conn_id = ensure_capture_sample_db(&db_runtime)
            .await
            .expect("seed capture sample db");
        // Calling twice must be idempotent.
        let conn_id_2 = ensure_capture_sample_db(&db_runtime)
            .await
            .expect("re-seed capture sample db");
        assert_eq!(conn_id, conn_id_2);

        db_runtime
            .connection_api()
            .connect(&conn_id)
            .await
            .expect("connect sample db");
        let result = db_runtime
            .query_api()
            .execute(&conn_id, CAPTURE_SAMPLE_QUERY_SQL)
            .await
            .expect("run sample query");
        let _ = db_runtime.connection_api().disconnect(&conn_id).await;
        let top = result.rows.first().and_then(|row| row.0.first()).cloned();
        (result.rows.len(), top)
    });

    let _ = std::fs::remove_dir_all(&temp_dir);
    assert_eq!(count, 6);
    assert!(top_name.is_some());
}
