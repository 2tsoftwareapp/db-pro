use super::*;

fn visible() -> Vec<String> {
    vec![
        "main.customers".into(),
        "main.order_items".into(),
        "main.orders".into(),
        "main.payments".into(),
    ]
}

#[test]
fn selection_supports_single_toggle_range_and_clear() {
    let ids = visible();
    let mut sel = SidebarSelection::default();

    sel.select_single("main.customers");
    assert_eq!(sel.len(), 1);
    assert!(!sel.is_multi());

    sel.select_range(&ids, "main.orders");
    assert_eq!(sel.len(), 3);
    assert!(sel.is_multi());
    assert_eq!(
        sel.ordered_targets(&ids, "main.order_items"),
        vec!["main.customers", "main.order_items", "main.orders"]
    );
    // Right-clicking an unselected table acts only on that table.
    assert_eq!(sel.ordered_targets(&ids, "main.payments"), vec!["main.payments"]);

    sel.toggle("main.order_items");
    assert_eq!(sel.len(), 2);
    assert!(!sel.contains("main.order_items"));

    sel.clear();
    assert_eq!(sel.len(), 0);
}

#[test]
fn batch_helpers_format_names_sql_and_agent_prompts() {
    let tables = vec![
        ("public".into(), "orders".into()),
        ("public".into(), "order items".into()),
    ];
    assert_eq!(
        format_batch_table_names("postgres", &tables, false),
        "orders\norder items"
    );
    assert_eq!(
        format_batch_table_names("postgres", &tables, true),
        "\"public\".\"orders\"\n\"public\".\"order items\""
    );

    let drop_sql = batch_table_sql("postgres", &tables, TableSqlTemplateKind::Drop).unwrap();
    assert_eq!(
        drop_sql,
        "DROP TABLE \"public\".\"orders\";\nDROP TABLE \"public\".\"order items\";"
    );
    assert!(batch_table_sql("sqlite", &tables, TableSqlTemplateKind::Truncate).is_err());

    let prompt = batch_ask_agent_prompt(&tables);
    assert!(prompt.contains("public.orders"));
    assert!(prompt.contains("public.order items"));
}
