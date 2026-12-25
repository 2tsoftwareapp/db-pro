use super::super::sidebar_fixture::{function, index, summary};
use super::*;

fn context(driver: &str) -> SidebarMenuContext<'_> {
    SidebarMenuContext {
        driver,
        readonly: false,
        pinned: false,
        selected_count: 1,
    }
}

fn target(cursor: SidebarCursor) -> SidebarMenuTarget {
    SidebarMenuTarget::of(&cursor, &summary()).unwrap()
}

fn object(kind: ObjectKind) -> SidebarMenuTarget {
    target(SidebarCursor::ObjectItem { kind, index: 0 })
}

fn table() -> SidebarMenuTarget {
    target(SidebarCursor::Table("public.orders".into()))
}

fn column() -> SidebarMenuTarget {
    target(SidebarCursor::Column {
        table_id: "public.orders".into(),
        column_index: 1,
    })
}

fn schema() -> SidebarMenuTarget {
    target(SidebarCursor::Schema("public".into()))
}

fn every_target() -> Vec<SidebarMenuTarget> {
    let mut targets = vec![
        schema(),
        column(),
        target(SidebarCursor::ForeignKey {
            table_id: "public.orders".into(),
            fk_index: 0,
        }),
    ];
    targets.extend(ObjectKind::ALL.map(object));
    targets
}

fn labels(entries: &[SidebarMenuEntry]) -> Vec<String> {
    entries
        .iter()
        .map(|entry| match entry {
            SidebarMenuEntry::Item(item) => item.label.to_string(),
            SidebarMenuEntry::Submenu { label, .. } => format!("{label} >"),
            SidebarMenuEntry::Separator => "-".to_owned(),
        })
        .collect()
}

fn blocked(target: &SidebarMenuTarget, ctx: SidebarMenuContext<'_>, action: SidebarMenuAction) -> Option<String> {
    let entries = sidebar_menu_entries(target, ctx);
    let item = find_menu_item(&entries, action).unwrap();
    item.disabled.as_ref().map(ToString::to_string)
}

#[test]
fn schema_menu_creates_objects_and_exports_ddl() {
    assert_eq!(
        labels(&sidebar_menu_entries(&schema(), context("postgres"))),
        [
            "New Table…",
            "New View…",
            "New Function…",
            "-",
            "View Schema ER",
            "Export Schema DDL",
            "Copy Schema Name",
            "-",
            "Refresh Schema",
            "Drop Schema…",
        ]
    );
}

#[test]
fn table_menu_generates_sql_and_names_what_the_engine_can_do() {
    let entries = sidebar_menu_entries(&table(), context("postgres"));
    assert_eq!(
        labels(&entries),
        [
            "View Data",
            "New Query with Table",
            "View / Edit DDL",
            "-",
            "Copy Qualified Name",
            "Generate SQL >",
            "Export Data >",
            "More >",
            "-",
            "Refresh",
            "Truncate / Drop…",
        ]
    );
    for kind in [
        TableSqlTemplateKind::Select,
        TableSqlTemplateKind::Insert,
        TableSqlTemplateKind::Update,
        TableSqlTemplateKind::Delete,
    ] {
        assert!(find_menu_item(&entries, SidebarMenuAction::Generate(kind)).is_some());
    }
    let sqlite = sidebar_menu_entries(&table(), context("sqlite"));
    assert_eq!(
        find_menu_item(&sqlite, SidebarMenuAction::Destroy).unwrap().label,
        "Empty / Drop…"
    );
}

#[test]
fn column_menu_filters_sorts_indexes_and_drops() {
    let entries = sidebar_menu_entries(&column(), context("postgres"));
    use SidebarMenuAction as A;
    for action in [
        A::FilterColumn,
        A::ColumnStats,
        A::SortAscending,
        A::SortDescending,
        A::EditColumn,
        A::CreateIndex,
        A::CopyName,
        A::Destroy,
    ] {
        assert_eq!(find_menu_item(&entries, action).unwrap().disabled, None, "{action:?}");
    }
}

#[test]
fn every_menu_ends_with_its_danger_item_and_has_no_stray_separator() {
    for target in every_target() {
        let entries = sidebar_menu_entries(&target, context("postgres"));
        let is_separator = |entry: &SidebarMenuEntry| *entry == SidebarMenuEntry::Separator;
        assert!(!is_separator(&entries[0]) && !is_separator(entries.last().unwrap()));
        assert!(!entries
            .windows(2)
            .any(|pair| is_separator(&pair[0]) && is_separator(&pair[1])));
        if matches!(target, SidebarMenuTarget::ForeignKey { .. }) {
            assert!(find_menu_item(&entries, SidebarMenuAction::Destroy).is_none());
            continue;
        }
        let Some(SidebarMenuEntry::Item(last)) = entries.last() else {
            panic!("{target:?} must end with an item");
        };
        assert_eq!(last.action, SidebarMenuAction::Destroy);
        assert_eq!(last.tint, MenuTint::Danger);
    }
}

#[test]
fn read_only_connections_block_every_change_but_keep_reads() {
    use SidebarMenuAction as A;
    let ctx = SidebarMenuContext {
        readonly: true,
        ..context("postgres")
    };
    for target in every_target() {
        let entries = sidebar_menu_entries(&target, ctx);
        if let Some(item) = find_menu_item(&entries, A::Destroy) {
            assert_eq!(item.disabled.as_deref(), Some("Read-only"), "{target:?}");
        }
    }
    for action in [A::NewTable, A::NewView, A::NewFunction] {
        assert_eq!(blocked(&schema(), ctx, action).as_deref(), Some("Read-only"));
    }
    for action in [A::EditColumn, A::CreateIndex] {
        assert_eq!(blocked(&column(), ctx, action).as_deref(), Some("Read-only"));
    }
    let entries = sidebar_menu_entries(&table(), ctx);
    assert!(find_menu_item(&entries, A::Maintain(TableMaintenanceKind::Vacuum)).is_none());
    assert_eq!(find_menu_item(&entries, A::OpenData).unwrap().disabled, None);
}

#[test]
fn sqlite_explains_what_it_cannot_do() {
    use SidebarMenuAction as A;
    let ctx = context("sqlite");
    assert_eq!(
        blocked(&schema(), ctx, A::NewFunction).as_deref(),
        Some("Not in sqlite")
    );
    assert_eq!(blocked(&schema(), ctx, A::Destroy).as_deref(), Some("Not in sqlite"));
    assert_eq!(blocked(&column(), ctx, A::EditColumn).as_deref(), Some("Not in sqlite"));
    assert_eq!(blocked(&column(), ctx, A::Destroy), None);
    assert_eq!(blocked(&schema(), ctx, A::NewTable), None);
}

#[test]
fn objects_owned_by_something_else_cannot_be_dropped_alone() {
    let mut primary = index("public", "orders", "orders_pkey");
    primary.primary = true;
    let mut unique = index("public", "orders", "orders_code_key");
    unique.origin = IndexOrigin::UniqueConstraint;
    let identity = SidebarMenuTarget::Sequence {
        schema: "public".into(),
        name: "orders_id_seq".into(),
        definition: String::new(),
        identity: true,
    };
    for (target, reason) in [
        (SidebarMenuTarget::Index(Box::new(primary)), "Primary key"),
        (SidebarMenuTarget::Index(Box::new(unique)), "Constraint"),
        (identity, "Identity column"),
    ] {
        assert_eq!(
            blocked(&target, context("postgres"), SidebarMenuAction::Destroy).as_deref(),
            Some(reason)
        );
    }
}

#[test]
fn trigger_functions_cannot_be_called_directly() {
    use SidebarMenuAction as A;
    let touch = SidebarMenuTarget::Function(Box::new(function("public", "touch", "trigger")));
    for action in [A::ExecuteRoutine, A::NewQuery] {
        assert_eq!(
            blocked(&touch, context("postgres"), action).as_deref(),
            Some("Trigger only")
        );
        assert_eq!(
            blocked(&object(ObjectKind::Functions), context("postgres"), action),
            None
        );
    }
}

#[test]
fn several_selected_tables_share_one_batch_menu() {
    let ctx = SidebarMenuContext {
        selected_count: 3,
        ..context("postgres")
    };
    let entries = sidebar_menu_entries(&table(), ctx);
    assert!(find_menu_item(&entries, SidebarMenuAction::OpenData).is_none());
    assert_eq!(
        find_menu_item(&entries, SidebarMenuAction::Destroy).unwrap().label,
        "Truncate / Drop (3)…"
    );
}

#[test]
fn names_are_plain_for_reading_and_quoted_for_sql() {
    assert_eq!(table().copy_name(), "orders");
    assert_eq!(table().title(), "public.orders");
    assert_eq!(table().qualified_name("postgres"), "\"public\".\"orders\"");
    assert_eq!(column().title(), "orders.customer_id");
    assert_eq!(object(ObjectKind::Functions).copy_name(), "calc_tax()");
}

#[test]
fn stale_rows_and_folders_have_no_target() {
    let summary = summary();
    for cursor in [
        SidebarCursor::Table("public.dropped".into()),
        SidebarCursor::ObjectItem {
            kind: ObjectKind::Sequences,
            index: 9,
        },
        SidebarCursor::ObjectGroup {
            schema: "public".into(),
            kind: ObjectKind::Tables,
        },
    ] {
        assert_eq!(SidebarMenuTarget::of(&cursor, &summary), None);
    }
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
fn agent_prompt_names_the_table() {
    assert!(ask_agent_table_prompt("main", "orders").contains("main.orders"));
    assert!(ask_agent_table_prompt("", "orders").contains("table orders:"));
}
