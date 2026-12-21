use super::*;
use db_pro_protocol::UiSchemaForeignKey;

fn table(name: &str, columns: &[&str]) -> UiTableSummary {
    UiTableSummary {
        schema: "public".into(),
        name: name.into(),
        row_count: None,
        columns: columns
            .iter()
            .map(|name| UiSchemaColumn {
                name: (*name).into(),
                data_type: "text".into(),
                nullable: false,
                is_primary_key: false,
            })
            .collect(),
        foreign_keys: Vec::<UiSchemaForeignKey>::new(),
    }
}

#[test]
fn object_kinds_have_distinct_icons() {
    let paths = ObjectKind::ALL.map(|kind| gpui_kit::assets::IconNamed::path(object_icon(kind)));
    for (index, path) in paths.iter().enumerate() {
        assert!(!paths[..index].contains(path));
    }
}

#[test]
fn column_badges_detect_pk_fk_and_nullable() {
    let column = UiSchemaColumn {
        name: "owner_id".into(),
        data_type: "integer".into(),
        nullable: true,
        is_primary_key: true,
    };
    assert_eq!(
        column_badges(&column, true),
        vec![ColumnBadge::Pk, ColumnBadge::Fk, ColumnBadge::Nullable]
    );
    assert_eq!(
        column_badges(&column, false),
        vec![ColumnBadge::Pk, ColumnBadge::Nullable]
    );
}

#[test]
fn expansion_is_keyed_by_table_id_and_order_is_stable() {
    let tables = [table("b", &["id", "name"]), table("a", &["id"])];
    let expanded = HashSet::from(["public.b".to_owned()]);
    assert_eq!(
        build_rows(&tables, &expanded, ""),
        vec![
            SidebarRow::Table {
                id: "public.b".into(),
                index: 0
            },
            SidebarRow::TableSection {
                table_id: "public.b".into(),
                table_index: 0,
                section: TableSectionKind::Columns,
                count: 2,
            },
            SidebarRow::Column {
                table_id: "public.b".into(),
                table_index: 0,
                column_index: 0
            },
            SidebarRow::Column {
                table_id: "public.b".into(),
                table_index: 0,
                column_index: 1
            },
            SidebarRow::TableSection {
                table_id: "public.b".into(),
                table_index: 0,
                section: TableSectionKind::Indexes,
                count: 0,
            },
            SidebarRow::TableSection {
                table_id: "public.b".into(),
                table_index: 0,
                section: TableSectionKind::ForeignKeys,
                count: 0,
            },
            SidebarRow::TableSection {
                table_id: "public.b".into(),
                table_index: 0,
                section: TableSectionKind::Triggers,
                count: 0,
            },
            SidebarRow::Table {
                id: "public.a".into(),
                index: 1
            },
        ]
    );
}

#[test]
fn filter_matches_columns_case_insensitively_and_keeps_parent() {
    let tables = [table("users", &["ID", "Email"]), table("orders", &["id"])];
    assert_eq!(
        build_rows(&tables, &HashSet::new(), "eMAIL"),
        vec![
            SidebarRow::Table {
                id: "public.users".into(),
                index: 0
            },
            SidebarRow::Column {
                table_id: "public.users".into(),
                table_index: 0,
                column_index: 1
            },
        ]
    );
    assert!(build_rows(&[], &HashSet::new(), "").is_empty());
}

#[test]
fn menu_labels_are_short_and_targets_have_their_own_actions() {
    let pg_ctx = SidebarMenuContext {
        driver: "postgres",
        readonly: false,
        pinned: false,
        selected_count: 1,
    };
    for target in [
        SidebarMenuTarget::Table,
        SidebarMenuTarget::Column,
        SidebarMenuTarget::Object,
    ] {
        let entries = sidebar_menu_entries(target, pg_ctx);
        assert!(!matches!(entries.first(), Some(SidebarMenuEntry::Separator)));
        assert!(!matches!(entries.last(), Some(SidebarMenuEntry::Separator)));
        for entry in &entries {
            match entry {
                SidebarMenuEntry::Item { label, .. } => {
                    assert!(label.chars().count() <= 22, "{label}");
                }
                SidebarMenuEntry::Submenu { label, .. } => {
                    assert!(label.chars().count() <= 22, "{label}");
                }
                SidebarMenuEntry::Separator => {}
            }
        }
    }
    let top_actions = |target| {
        sidebar_menu_entries(target, pg_ctx)
            .into_iter()
            .filter_map(|entry| match entry {
                SidebarMenuEntry::Item { action, .. } => Some(action),
                SidebarMenuEntry::Submenu { .. } | SidebarMenuEntry::Separator => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(top_actions(SidebarMenuTarget::Table)[0], SidebarMenuAction::ViewData);
    assert_eq!(
        top_actions(SidebarMenuTarget::Column),
        vec![SidebarMenuAction::InsertName, SidebarMenuAction::CopyName]
    );
    assert_eq!(
        top_actions(SidebarMenuTarget::Object)[0],
        SidebarMenuAction::OpenDefinition
    );
}

#[test]
fn select_rows_sql_uses_each_driver_row_limit_and_quotes_names() {
    assert_eq!(
        select_rows_sql("oracle", "PAAS_DEV", "AP_TERMS"),
        "SELECT * FROM \"PAAS_DEV\".\"AP_TERMS\" FETCH FIRST 100 ROWS ONLY;"
    );
    assert!(select_rows_sql("sqlserver", "dbo", "t").starts_with("SELECT TOP 100 * FROM "));
    assert!(select_rows_sql("postgres", "public", "orders").ends_with(" LIMIT 100;"));
    assert!(select_rows_sql("sqlite", "main", "we\"ird").contains("\"we\"\"ird\""));
}

#[test]
fn danger_actions_respect_driver_capabilities_and_readonly_connections() {
    let pg = sidebar_menu_entries(
        SidebarMenuTarget::Table,
        SidebarMenuContext {
            driver: "postgres",
            readonly: false,
            pinned: false,
            selected_count: 1,
        },
    );
    assert!(matches!(
        pg.last(),
        Some(SidebarMenuEntry::Item {
            action: SidebarMenuAction::DropTable,
            ..
        })
    ));
    let pg_dangers: Vec<_> = pg
        .iter()
        .filter_map(|entry| match entry {
            SidebarMenuEntry::Item { action, .. } if action.is_danger() => Some(*action),
            _ => None,
        })
        .collect();
    assert_eq!(
        pg_dangers,
        vec![
            SidebarMenuAction::EmptyTable,
            SidebarMenuAction::TruncateTable,
            SidebarMenuAction::DropTable,
        ]
    );

    let sqlite = sidebar_menu_entries(
        SidebarMenuTarget::Table,
        SidebarMenuContext {
            driver: "sqlite",
            readonly: false,
            pinned: true,
            selected_count: 1,
        },
    );
    assert!(!sqlite.iter().any(|entry| matches!(
        entry,
        SidebarMenuEntry::Item {
            action: SidebarMenuAction::TruncateTable,
            ..
        }
    )));
    assert!(sqlite.iter().any(|entry| matches!(
        entry,
        SidebarMenuEntry::Item {
            action: SidebarMenuAction::TogglePin,
            label,
            ..
        } if label == "Unpin Table"
    )));

    let readonly = sidebar_menu_entries(
        SidebarMenuTarget::Table,
        SidebarMenuContext {
            driver: "postgres",
            readonly: true,
            pinned: false,
            selected_count: 1,
        },
    );
    assert!(!readonly.iter().any(|entry| matches!(
        entry,
        SidebarMenuEntry::Item { action, .. }
            if action.is_danger() || *action == SidebarMenuAction::RenameTable
    )));

    let batch = sidebar_menu_entries(
        SidebarMenuTarget::Table,
        SidebarMenuContext {
            driver: "postgres",
            readonly: false,
            pinned: false,
            selected_count: 3,
        },
    );
    assert!(batch.iter().any(|entry| matches!(
        entry,
        SidebarMenuEntry::Item {
            action: SidebarMenuAction::DropTable,
            label,
            ..
        } if label == "Drop Tables (3)…"
    )));
}

#[test]
fn pin_toggle_and_locate_table_in_sql_work() {
    let mut pins = Vec::new();
    assert!(toggle_pinned_table(&mut pins, "main.orders"));
    assert_eq!(pins, vec!["main.orders"]);
    assert!(!toggle_pinned_table(&mut pins, "main.orders"));
    assert!(pins.is_empty());

    let tables = [table("customers", &["id"]), table("orders", &["id", "customer_id"])];
    let sql = "SELECT * FROM public.orders o JOIN customers c ON o.customer_id = c.id";
    // Cursor on "customers"
    let cust_pos = sql.find("customers").unwrap() + 3;
    assert_eq!(
        locate_table_in_sql(sql, cust_pos, &tables),
        Some("public.customers".into())
    );
    // Cursor on "SELECT" falls back to first referenced table ("public.orders")
    assert_eq!(locate_table_in_sql(sql, 2, &tables), Some("public.orders".into()));
    assert_eq!(locate_table_in_sql("", 0, &tables), None);
}

#[test]
fn expanded_table_emits_foreign_keys_and_triggers_and_keyboard_climbs_back() {
    let mut orders = table("orders", &["id", "customer_id"]);
    orders.foreign_keys.push(db_pro_protocol::UiSchemaForeignKey {
        name: "fk_orders_customer".into(),
        from_columns: vec!["customer_id".into()],
        to_schema: "public".into(),
        to_table: "customers".into(),
        to_columns: vec!["id".into()],
    });
    let indexes = [db_pro_protocol::UiSchemaIndex {
        schema: "public".into(),
        table_name: "orders".into(),
        name: "idx_orders_customer".into(),
        columns: vec!["customer_id".into()],
        unique: false,
        primary: false,
    }];
    let triggers = [db_pro_protocol::UiTriggerSummary {
        schema: "public".into(),
        name: "trg_orders_audit".into(),
        table_name: "orders".into(),
        timing: "AFTER".into(),
        event: "INSERT".into(),
        definition: "CREATE TRIGGER trg_orders_audit ...".into(),
        enabled: false,
    }];
    let tables = [orders];
    let expanded = HashSet::from(["public.orders".to_owned()]);
    let matcher = super::super::sidebar_filter::SidebarQueryMatcher::compile(
        "",
        super::super::sidebar_filter::SidebarSearchMode::Contains,
    );
    let persistent = db_pro_core::domain::history::SidebarTableNameFilter::default();
    let collapsed_sections = HashSet::new();
    let expanded_sections = HashSet::from([
        TableSectionKind::Indexes.key_for("public.orders"),
        TableSectionKind::ForeignKeys.key_for("public.orders"),
        TableSectionKind::Triggers.key_for("public.orders"),
    ]);
    let rows = build_rows_filtered(&SidebarRowQuery {
        tables: &tables,
        indexes: &indexes,
        triggers: &triggers,
        expanded_ids: &expanded,
        collapsed_sections: &collapsed_sections,
        expanded_sections: &expanded_sections,
        sort_order: SidebarSortOrder::Default,
        matcher: &matcher,
        persistent: &persistent,
        active_schema: None,
        hidden_table_ids: &collapsed_sections,
    });
    assert_eq!(rows.len(), 10);
    assert!(matches!(
        rows[1],
        SidebarRow::TableSection {
            section: TableSectionKind::Columns,
            count: 2,
            ..
        }
    ));
    assert!(matches!(rows[5], SidebarRow::Index { index_pos: 0, .. }));
    assert!(matches!(rows[7], SidebarRow::ForeignKey { fk_index: 0, .. }));
    assert!(matches!(rows[9], SidebarRow::Trigger { trigger_index: 0, .. }));

    let idx_cursor = SidebarCursor::Index {
        table_id: "public.orders".into(),
        index_pos: 0,
    };
    assert_eq!(
        sidebar_key_effect(&rows, &expanded, Some(&idx_cursor), SidebarKey::Left),
        SidebarKeyEffect::Move(SidebarCursor::Table("public.orders".into()), 0)
    );
    let fk_cursor = SidebarCursor::ForeignKey {
        table_id: "public.orders".into(),
        fk_index: 0,
    };
    assert_eq!(
        sidebar_key_effect(&rows, &expanded, Some(&fk_cursor), SidebarKey::Left),
        SidebarKeyEffect::Move(SidebarCursor::Table("public.orders".into()), 0)
    );
    let trg_cursor = SidebarCursor::Trigger {
        table_id: "public.orders".into(),
        trigger_index: 0,
    };
    assert_eq!(
        sidebar_key_effect(&rows, &expanded, Some(&trg_cursor), SidebarKey::Left),
        SidebarKeyEffect::Move(SidebarCursor::Table("public.orders".into()), 0)
    );
}

#[test]
fn unified_explorer_tree_shows_tables_views_functions_triggers_and_toggles_sections() {
    let summary = db_pro_protocol::UiSchemaSummary {
        schemas: vec!["main".into()],
        tables: vec!["orders".into()],
        columns: vec!["id".into(), "total".into()],
        table_details: vec![table("orders", &["id", "total"])],
        views: vec![db_pro_protocol::UiViewSummary {
            schema: "main".into(),
            name: "v_active_orders".into(),
            definition: "SELECT * FROM orders".into(),
        }],
        functions: vec![db_pro_protocol::UiFunctionSummary {
            schema: "main".into(),
            name: "calc_tax".into(),
            routine_type: "FUNCTION".into(),
            data_type: "numeric".into(),
            definition: String::new(),
            identity_arguments: String::new(),
            language: "sql".into(),
            volatility: String::new(),
            security_definer: false,
            parameters: vec![],
        }],
        triggers: vec![db_pro_protocol::UiTriggerSummary {
            schema: "main".into(),
            name: "trg_orders".into(),
            table_name: "orders".into(),
            timing: "AFTER".into(),
            event: "INSERT".into(),
            definition: String::new(),
            enabled: true,
        }],
        indexes: vec![],
    };
    let matcher = super::super::sidebar_filter::SidebarQueryMatcher::compile(
        "",
        super::super::sidebar_filter::SidebarSearchMode::Contains,
    );
    let groups = HashSet::from([ObjectKind::Tables, ObjectKind::Views]);
    let table_rows = vec![SidebarRow::Table {
        id: "public.orders".into(),
        index: 0,
    }];
    let rows = build_unified_explorer_rows(
        &summary,
        table_rows,
        &UnifiedExplorerOptions {
            expanded_groups: &groups,
            visible_kinds: &HashSet::new(),
            sort_order: SidebarSortOrder::Default,
            matcher: &matcher,
            active_schema: None,
        },
    );
    assert!(matches!(
        rows[0],
        SidebarRow::ObjectGroup {
            kind: ObjectKind::Tables,
            count: 1
        }
    ));
    assert!(matches!(rows[1], SidebarRow::Table { .. }));
    assert!(matches!(
        rows[2],
        SidebarRow::ObjectGroup {
            kind: ObjectKind::Views,
            count: 1
        }
    ));
    assert!(matches!(
        rows[3],
        SidebarRow::ObjectItem {
            kind: ObjectKind::Views,
            index: 0
        }
    ));
    assert!(matches!(
        rows[4],
        SidebarRow::ObjectGroup {
            kind: ObjectKind::Functions,
            count: 1
        }
    ));
    assert!(matches!(
        rows[5],
        SidebarRow::ObjectGroup {
            kind: ObjectKind::Triggers,
            count: 1
        }
    ));

    // Type filter limits tree to only selected object kinds
    let views_only = build_unified_explorer_rows(
        &summary,
        vec![SidebarRow::Table {
            id: "public.orders".into(),
            index: 0,
        }],
        &UnifiedExplorerOptions {
            expanded_groups: &groups,
            visible_kinds: &HashSet::from([ObjectKind::Views]),
            sort_order: SidebarSortOrder::Default,
            matcher: &matcher,
            active_schema: None,
        },
    );
    assert_eq!(views_only.len(), 2);
    assert!(matches!(
        views_only[0],
        SidebarRow::ObjectGroup {
            kind: ObjectKind::Views,
            count: 1
        }
    ));

    // Sort order Asc / Desc sorts tables alphabetically
    let unsorted = [
        table("zebra", &["id"]),
        table("alpha", &["id"]),
        table("middle", &["id"]),
    ];
    let empty = HashSet::new();
    let persistent = db_pro_core::domain::history::SidebarTableNameFilter::default();
    let desc_rows = build_rows_filtered(&SidebarRowQuery {
        tables: &unsorted,
        indexes: &[],
        triggers: &[],
        expanded_ids: &empty,
        collapsed_sections: &empty,
        expanded_sections: &empty,
        sort_order: SidebarSortOrder::Desc,
        matcher: &matcher,
        persistent: &persistent,
        active_schema: None,
        hidden_table_ids: &empty,
    });
    let names: Vec<&str> = desc_rows
        .iter()
        .filter_map(|r| match r {
            SidebarRow::Table { index, .. } => Some(unsorted[*index].name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(names, vec!["zebra", "middle", "alpha"]);
}

#[test]
fn large_schema_five_thousand_tables_builds_and_filters_fast() {
    let tables: Vec<UiTableSummary> = (0..5_000)
        .map(|i| in_schema(&format!("schema_{}", i % 10), &format!("tbl_record_{i:04}")))
        .collect();
    let expanded = HashSet::new();
    let matcher = super::super::sidebar_filter::SidebarQueryMatcher::compile(
        "record_499",
        super::super::sidebar_filter::SidebarSearchMode::Contains,
    );
    let persistent = db_pro_core::domain::history::SidebarTableNameFilter::default();
    let started = std::time::Instant::now();
    let empty_sections = HashSet::new();
    let rows = build_rows_filtered(&SidebarRowQuery {
        tables: &tables,
        indexes: &[],
        triggers: &[],
        expanded_ids: &expanded,
        collapsed_sections: &empty_sections,
        expanded_sections: &empty_sections,
        sort_order: SidebarSortOrder::Default,
        matcher: &matcher,
        persistent: &persistent,
        active_schema: None,
        hidden_table_ids: &empty_sections,
    });
    let grouped = group_by_schema(rows, &tables, &HashSet::new(), true);
    let elapsed = started.elapsed();
    assert!(grouped
        .iter()
        .any(|r| matches!(r, SidebarRow::Table { id, .. } if id.ends_with("tbl_record_4999"))));
    assert!(elapsed.as_millis() < 500, "5k table filter took {elapsed:?}");
}

#[test]
fn drop_and_agent_text_quote_or_name_the_table() {
    assert_eq!(
        db_pro_core::application::table_sql_templates::generate_table_sql(
            "oracle",
            "PAAS_DEV",
            "T\"X",
            &[],
            &[],
            db_pro_core::application::table_sql_templates::TableSqlTemplateKind::Drop,
        )
        .unwrap(),
        "DROP TABLE \"PAAS_DEV\".\"T\"\"X\";"
    );
    assert!(ask_agent_table_prompt("main", "orders").contains("main.orders"));
    assert!(ask_agent_table_prompt("", "orders").contains("table orders:"));
}

fn nav_rows() -> Vec<SidebarRow> {
    vec![
        SidebarRow::Table {
            id: "main.a".into(),
            index: 0,
        },
        SidebarRow::Column {
            table_id: "main.a".into(),
            table_index: 0,
            column_index: 0,
        },
        SidebarRow::Column {
            table_id: "main.a".into(),
            table_index: 0,
            column_index: 1,
        },
        SidebarRow::Table {
            id: "main.b".into(),
            index: 1,
        },
    ]
}

#[test]
fn arrows_walk_rows_and_stop_at_the_ends() {
    let rows = nav_rows();
    let open = HashSet::from(["main.a".to_owned()]);
    let first = SidebarCursor::Table("main.a".into());
    let last = SidebarCursor::Table("main.b".into());
    assert_eq!(
        sidebar_key_effect(&rows, &open, None, SidebarKey::Down),
        SidebarKeyEffect::Move(first.clone(), 0)
    );
    assert_eq!(
        sidebar_key_effect(&rows, &open, Some(&first), SidebarKey::Up),
        SidebarKeyEffect::None
    );
    assert_eq!(
        sidebar_key_effect(&rows, &open, Some(&last), SidebarKey::Down),
        SidebarKeyEffect::None
    );
    assert_eq!(
        sidebar_key_effect(&rows, &open, Some(&first), SidebarKey::Down),
        SidebarKeyEffect::Move(
            SidebarCursor::Column {
                table_id: "main.a".into(),
                column_index: 0
            },
            1
        )
    );
}

#[test]
fn right_expands_then_enters_and_left_climbs_then_collapses() {
    let rows = nav_rows();
    let open = HashSet::from(["main.a".to_owned()]);
    let a = SidebarCursor::Table("main.a".into());
    let b = SidebarCursor::Table("main.b".into());
    let col = SidebarCursor::Column {
        table_id: "main.a".into(),
        column_index: 1,
    };
    assert_eq!(
        sidebar_key_effect(&rows, &open, Some(&b), SidebarKey::Right),
        SidebarKeyEffect::Expand("main.b".into())
    );
    assert!(matches!(
        sidebar_key_effect(&rows, &open, Some(&a), SidebarKey::Right),
        SidebarKeyEffect::Move(_, 1)
    ));
    assert_eq!(
        sidebar_key_effect(&rows, &open, Some(&col), SidebarKey::Left),
        SidebarKeyEffect::Move(a.clone(), 0)
    );
    assert_eq!(
        sidebar_key_effect(&rows, &open, Some(&a), SidebarKey::Left),
        SidebarKeyEffect::Collapse("main.a".into())
    );
    assert_eq!(
        sidebar_key_effect(&rows, &open, Some(&b), SidebarKey::Left),
        SidebarKeyEffect::None
    );
    assert_eq!(
        sidebar_key_effect(&rows, &open, Some(&col), SidebarKey::Enter),
        SidebarKeyEffect::Activate(col)
    );
}

#[test]
fn stale_cursor_restarts_at_the_first_row_and_keys_are_mapped() {
    let rows = nav_rows();
    let gone = SidebarCursor::Table("main.zz".into());
    assert!(matches!(
        sidebar_key_effect(&rows, &HashSet::new(), Some(&gone), SidebarKey::Up),
        SidebarKeyEffect::Move(_, 0)
    ));
    assert_eq!(
        sidebar_key_effect(&[], &HashSet::new(), None, SidebarKey::Down),
        SidebarKeyEffect::None
    );
    assert_eq!(SidebarKey::from_keystroke("left"), Some(SidebarKey::Left));
    assert_eq!(SidebarKey::from_keystroke("a"), None);
}

fn in_schema(schema: &str, name: &str) -> UiTableSummary {
    let mut summary = table(name, &["id"]);
    summary.schema = schema.to_owned();
    summary
}

#[test]
fn single_schema_has_no_headers() {
    let tables = [table("a", &["id"]), table("b", &["id"])];
    let rows = build_rows(&tables, &HashSet::new(), "");
    assert_eq!(group_by_schema(rows.clone(), &tables, &HashSet::new(), false), rows);
}

#[test]
fn schemas_group_in_first_seen_order_and_collapse() {
    let tables = [in_schema("APP", "a"), in_schema("HR", "b"), in_schema("APP", "c")];
    let rows = build_rows(&tables, &HashSet::new(), "");
    let open = HashSet::from(["APP".to_owned()]);
    assert_eq!(
        group_by_schema(rows.clone(), &tables, &open, false),
        vec![
            SidebarRow::Schema {
                name: "APP".into(),
                table_count: 2
            },
            SidebarRow::Table {
                id: "APP.a".into(),
                index: 0
            },
            SidebarRow::Table {
                id: "APP.c".into(),
                index: 2
            },
            SidebarRow::Schema {
                name: "HR".into(),
                table_count: 1
            },
        ]
    );
    let filtered = group_by_schema(rows, &tables, &HashSet::new(), true);
    assert_eq!(
        filtered.len(),
        5,
        "an active filter shows matches inside collapsed schemas"
    );
}

#[test]
fn schema_rows_toggle_and_tables_climb_to_their_schema() {
    let rows = vec![
        SidebarRow::Schema {
            name: "APP".into(),
            table_count: 1,
        },
        SidebarRow::Table {
            id: "APP.a".into(),
            index: 0,
        },
        SidebarRow::Schema {
            name: "HR".into(),
            table_count: 1,
        },
    ];
    let none = HashSet::new();
    let app = SidebarCursor::Schema("APP".into());
    let hr = SidebarCursor::Schema("HR".into());
    let a = SidebarCursor::Table("APP.a".into());
    assert!(matches!(
        sidebar_key_effect(&rows, &none, Some(&app), SidebarKey::Right),
        SidebarKeyEffect::Move(_, 1)
    ));
    assert_eq!(
        sidebar_key_effect(&rows, &none, Some(&hr), SidebarKey::Right),
        SidebarKeyEffect::ToggleSchema("HR".into())
    );
    assert_eq!(
        sidebar_key_effect(&rows, &none, Some(&app), SidebarKey::Left),
        SidebarKeyEffect::ToggleSchema("APP".into())
    );
    assert_eq!(
        sidebar_key_effect(&rows, &none, Some(&hr), SidebarKey::Left),
        SidebarKeyEffect::None
    );
    assert_eq!(
        sidebar_key_effect(&rows, &none, Some(&a), SidebarKey::Left),
        SidebarKeyEffect::Move(app, 0)
    );
    assert_eq!(
        sidebar_key_effect(&rows, &none, Some(&hr), SidebarKey::Enter),
        SidebarKeyEffect::ToggleSchema("HR".into())
    );
}

#[test]
fn active_schema_filters_tables_and_virtual_groups_wrap_without_duplication() {
    let tables = [
        in_schema("public", "users"),
        in_schema("public", "orders"),
        in_schema("analytics", "events"),
    ];
    let empty = HashSet::new();
    let wrapped = HashSet::from(["public.orders".to_owned()]);
    let persistent = db_pro_core::domain::history::SidebarTableNameFilter::default();
    let empty_matcher = super::super::sidebar_filter::SidebarQueryMatcher::compile(
        "",
        super::super::sidebar_filter::SidebarSearchMode::Contains,
    );

    let rows = build_rows_filtered(&SidebarRowQuery {
        tables: &tables,
        indexes: &[],
        triggers: &[],
        expanded_ids: &empty,
        collapsed_sections: &empty,
        expanded_sections: &empty,
        sort_order: SidebarSortOrder::Default,
        matcher: &empty_matcher,
        persistent: &persistent,
        active_schema: Some("public"),
        hidden_table_ids: &wrapped,
    });
    let ids: Vec<&str> = rows
        .iter()
        .filter_map(|r| match r {
            SidebarRow::Table { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(ids, vec!["public.users"]);

    // Active search still finds wrapped tables.
    let search = super::super::sidebar_filter::SidebarQueryMatcher::compile(
        "ord",
        super::super::sidebar_filter::SidebarSearchMode::Contains,
    );
    let searched = build_rows_filtered(&SidebarRowQuery {
        tables: &tables,
        indexes: &[],
        triggers: &[],
        expanded_ids: &empty,
        collapsed_sections: &empty,
        expanded_sections: &empty,
        sort_order: SidebarSortOrder::Default,
        matcher: &search,
        persistent: &persistent,
        active_schema: Some("public"),
        hidden_table_ids: &wrapped,
    });
    assert!(searched
        .iter()
        .any(|r| matches!(r, SidebarRow::Table { id, .. } if id == "public.orders")));
}

#[test]
fn connection_root_toggles_and_navigates_into_children() {
    let rows = vec![
        SidebarRow::ConnectionRoot {
            name: "Local PG".into(),
            database: "app".into(),
            driver: "PostgreSQL".into(),
        },
        SidebarRow::Schema {
            name: "public".into(),
            table_count: 1,
        },
    ];
    let none = HashSet::new();
    let root = SidebarCursor::ConnectionRoot;
    assert_eq!(
        sidebar_key_effect(&rows, &none, Some(&root), SidebarKey::Enter),
        SidebarKeyEffect::ToggleConnection
    );
    assert_eq!(
        sidebar_key_effect(&rows, &none, Some(&root), SidebarKey::Left),
        SidebarKeyEffect::ToggleConnection
    );
    assert_eq!(
        sidebar_key_effect(&rows, &none, Some(&root), SidebarKey::Right),
        SidebarKeyEffect::Move(SidebarCursor::Schema("public".into()), 1)
    );
}
