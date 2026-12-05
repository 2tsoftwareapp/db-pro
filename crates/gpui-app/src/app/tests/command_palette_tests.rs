use super::*;

fn sample_entry(title: &str, subtitle: &str) -> PaletteEntry {
    PaletteEntry {
        icon: LucideIcon::Table,
        title: title.to_owned(),
        subtitle: subtitle.to_owned(),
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
fn quick_open_scope_filters_kinds() {
    let entries = vec![
        (QuickOpenKind::Table, sample_entry("orders", "Table")),
        (QuickOpenKind::Column, sample_entry("order_id", "Column")),
        (QuickOpenKind::SavedQuery, sample_entry("recent_orders", "Saved Query")),
        (QuickOpenKind::WorkspaceFile, sample_entry("orders.sql", "File")),
    ];
    let tables = rank_quick_open_candidates(&entries, "", QuickOpenScope::Tables, 10);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].title, "orders");

    let columns = rank_quick_open_candidates(&entries, "", QuickOpenScope::Columns, 10);
    assert_eq!(columns.len(), 1);
    assert_eq!(columns[0].title, "order_id");

    let files = rank_quick_open_candidates(&entries, "", QuickOpenScope::Files, 10);
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].title, "orders.sql");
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
