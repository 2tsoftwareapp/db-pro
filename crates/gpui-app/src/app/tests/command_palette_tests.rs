use super::*;

fn sample_entry(title: &str, subtitle: &str) -> PaletteEntry {
    PaletteEntry {
        icon: LucideIcon::Table,
        title: title.to_owned(),
        subtitle: subtitle.to_owned(),
        preview_detail: subtitle.to_owned(),
        shortcut: None,
        action: PaletteAction::ToggleTheme,
    }
}

fn sample_entry_with_preview(title: &str, subtitle: &str, preview_detail: &str) -> PaletteEntry {
    PaletteEntry {
        icon: LucideIcon::FileText,
        title: title.to_owned(),
        subtitle: subtitle.to_owned(),
        preview_detail: preview_detail.to_owned(),
        shortcut: None,
        action: PaletteAction::ToggleTheme,
    }
}

#[test]
fn quick_open_ranks_exact_and_prefix_matches_first() {
    let entries = vec![
        (
            QuickOpenKind::History,
            sample_entry("SELECT * FROM users_log", "History"),
        ),
        (
            QuickOpenKind::Table,
            sample_entry("users_archive", "Table · public.users_archive"),
        ),
        (QuickOpenKind::Table, sample_entry("users", "Table · public.users")),
        (QuickOpenKind::Column, sample_entry("user_id", "Column · public.orders")),
    ];
    let ranked = rank_quick_open_candidates(&entries, "users", QuickOpenScope::All, 10);
    assert_eq!(ranked[0].title, "users");
    assert_eq!(ranked[1].title, "users_archive");
}

#[test]
fn quick_open_scope_filters_kinds_including_database_functions_actions_and_text() {
    let entries = vec![
        (QuickOpenKind::Connection, sample_entry("prod_pg", "Postgres")),
        (QuickOpenKind::Table, sample_entry("orders", "Table")),
        (QuickOpenKind::View, sample_entry("active_orders", "View")),
        (QuickOpenKind::Function, sample_entry("calc_total", "Function")),
        (QuickOpenKind::Column, sample_entry("order_id", "Column")),
        (
            QuickOpenKind::SavedQuery,
            sample_entry_with_preview(
                "recent_orders",
                "Saved Query",
                "SELECT id, total_cents FROM orders WHERE status = 'paid'",
            ),
        ),
        (QuickOpenKind::WorkspaceFile, sample_entry("orders.sql", "File")),
    ];
    let tables = rank_quick_open_candidates(&entries, "", QuickOpenScope::Tables, 10);
    assert_eq!(tables.len(), 2);
    assert!(tables.iter().any(|e| e.title == "orders"));
    assert!(tables.iter().any(|e| e.title == "active_orders"));

    let database = rank_quick_open_candidates(&entries, "", QuickOpenScope::Database, 10);
    assert_eq!(database.len(), 3);

    let functions = rank_quick_open_candidates(&entries, "", QuickOpenScope::Functions, 10);
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].title, "calc_total");

    let columns = rank_quick_open_candidates(&entries, "", QuickOpenScope::Columns, 10);
    assert_eq!(columns.len(), 1);
    assert_eq!(columns[0].title, "order_id");

    let files = rank_quick_open_candidates(&entries, "", QuickOpenScope::Files, 10);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].title, "orders.sql");

    let actions = rank_quick_open_candidates(&entries, "", QuickOpenScope::Actions, 10);
    assert!(actions.is_empty());

    let text = rank_quick_open_candidates(&entries, "total_cents", QuickOpenScope::Text, 10);
    assert_eq!(text.len(), 1);
    assert_eq!(text[0].title, "recent_orders");
}

#[test]
fn quick_open_tab_results_activate_distinct_ids_for_identical_tabs() {
    let cache = QuickOpenConnectionCache {
        workspace_files: vec!["sql/monthly_report.sql".to_owned()],
        ..Default::default()
    };
    let sql = "SELECT * FROM invoices WHERE currency = 'VND';";
    let tabs = ["query-5", "query-2"].map(|id| (id.to_owned(), "Query 1".to_owned(), sql.to_owned()));
    let mut candidates = Vec::new();
    collect_cached_candidates(&cache, "postgres", &mut candidates);
    collect_tab_candidates(&tabs, &mut candidates);
    let hits = rank_quick_open_candidates(&candidates, "currency = 'VND'", QuickOpenScope::Text, 10);
    assert_eq!(hits.len(), 2);
    let mut ids = hits
        .iter()
        .map(|hit| match &hit.action {
            PaletteAction::ActivateTab(id) => id.as_str(),
            _ => panic!("selecting a Tab result must reuse its open editor"),
        })
        .collect::<Vec<_>>();
    ids.sort_unstable();
    assert_eq!(ids, ["query-2", "query-5"]);
}

#[test]
fn quick_open_history_results_keep_opening_sql() {
    let sql = "SELECT 1;";
    let cache = QuickOpenConnectionCache {
        history: vec![UiQueryHistoryEntry {
            id: "history-1".to_owned(),
            sql: sql.to_owned(),
            connection_id: None,
            schema: None,
            started_at: String::new(),
            duration_ms: 1,
            status: db_pro_protocol::UiQueryHistoryStatus::Success,
            row_count: None,
            affected_rows: None,
            error_code: None,
            error_summary: None,
            source: None,
        }],
        ..Default::default()
    };
    let mut candidates = Vec::new();
    collect_cached_candidates(&cache, "postgres", &mut candidates);
    assert!(matches!(
        candidates.as_slice(),
        [(QuickOpenKind::History, PaletteEntry { action: PaletteAction::OpenSql(query), .. })]
        if query == sql
    ));
}

#[test]
fn open_table_and_column_sql_quote_identifiers_safely() {
    assert_eq!(
        format_open_table_sql("postgres", "public", "user"),
        "SELECT * FROM \"public\".\"user\" LIMIT 100;"
    );
    assert_eq!(
        format_open_table_sql("postgres", "my schema", "bad\"table"),
        "SELECT * FROM \"my schema\".\"bad\"\"table\" LIMIT 100;"
    );
    assert_eq!(
        format_open_table_sql("sqlite", "", "order items"),
        "SELECT * FROM \"order items\" LIMIT 100;"
    );
    assert_eq!(
        format_open_table_sql("mysql", "app", "select"),
        "SELECT * FROM `app`.`select` LIMIT 100;"
    );

    assert_eq!(
        format_open_column_sql("postgres", "public", "order", "group by"),
        "SELECT \"group by\" FROM \"public\".\"order\" LIMIT 100;"
    );
    assert_eq!(
        format_open_column_sql("postgres", "", "a\"b", "c\"d"),
        "SELECT \"c\"\"d\" FROM \"a\"\"b\" LIMIT 100;"
    );
    assert_eq!(
        format_open_column_sql("mysql", "db`1", "tbl", "col`name"),
        "SELECT `col``name` FROM `db``1`.`tbl` LIMIT 100;"
    );
}

#[test]
fn command_palette_snippets_use_tab_stop_placeholders() {
    for (name, template) in SNIPPETS {
        assert!(
            template.contains("${1:"),
            "snippet '{name}' should declare a ${{1:...}} tab stop"
        );
        assert!(
            !template.contains("$1,") && !template.contains("$1;") && !template.contains("$2)"),
            "snippet '{name}' must not leave bare SQL parameter placeholders"
        );
    }
}

#[test]
fn quick_open_fuzzy_matches_word_boundaries() {
    let entries = vec![
        (
            QuickOpenKind::Table,
            sample_entry("order_items", "Table · main.order_items"),
        ),
        (
            QuickOpenKind::Column,
            sample_entry("customer_id", "Column · main.orders"),
        ),
        (QuickOpenKind::Table, sample_entry("invoices", "Table · main.invoices")),
    ];
    let oi = rank_quick_open_candidates(&entries, "oi", QuickOpenScope::All, 10);
    assert_eq!(oi.first().map(|e| e.title.as_str()), Some("order_items"));

    let cid = rank_quick_open_candidates(&entries, "cid", QuickOpenScope::All, 10);
    assert_eq!(cid.first().map(|e| e.title.as_str()), Some("customer_id"));
}
