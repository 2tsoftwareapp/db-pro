use super::*;

#[test]
fn query_matcher_supports_contains_fuzzy_regex_and_schema_dot_table() {
    let contains = SidebarQueryMatcher::compile("public.ord", SidebarSearchMode::Contains);
    assert!(contains.matches_table("public", "orders"));
    assert!(!contains.matches_table("audit", "orders"));
    assert_eq!(contains.highlight_spans("orders"), Some(vec![(0, 3)]));

    let fuzzy = SidebarQueryMatcher::compile("oit", SidebarSearchMode::Fuzzy);
    assert!(fuzzy.matches_table("main", "order_items"));
    assert!(!fuzzy.matches_table("main", "customers"));
    assert!(fuzzy.highlight_spans("order_items").is_some());

    let regex = SidebarQueryMatcher::compile("^ord.*s$", SidebarSearchMode::Regex);
    assert!(regex.regex_error.is_none());
    assert!(regex.matches_table("main", "orders"));
    assert!(regex.matches_table("main", "order_items"));
    assert!(!regex.matches_table("main", "customers"));

    let bad_regex = SidebarQueryMatcher::compile("[unclosed", SidebarSearchMode::Regex);
    assert!(bad_regex.regex_error.is_some());
    assert!(!bad_regex.matches_table("main", "orders"));
}

#[test]
fn wildcard_and_persistent_filter_apply_include_and_exclude_rules() {
    assert!(wildcard_matches("ord*", "orders"));
    assert!(wildcard_matches("*_items", "order_items"));
    assert!(wildcard_matches("user_?", "users1"));
    assert!(!wildcard_matches("user_?", "users12"));
    assert!(wildcard_matches("ORD%", "orders"));

    let filter = SidebarTableNameFilter {
        include: vec!["ord*".into(), "cust*".into()],
        exclude: vec!["*_bak".into()],
    };
    assert!(passes_persistent_table_filter(&filter, "main", "orders"));
    assert!(passes_persistent_table_filter(&filter, "main", "customers"));
    assert!(!passes_persistent_table_filter(&filter, "main", "orders_bak"));
    assert!(!passes_persistent_table_filter(&filter, "main", "audit_logs"));

    assert_eq!(
        parse_filter_patterns(" ord* , *_bak \n tmp_* "),
        vec!["ord*", "*_bak", "tmp_*"]
    );
}

#[test]
fn auto_mode_detects_text_fuzzy_and_regex() {
    // Plain text + schema.table
    let text = SidebarQueryMatcher::compile("public.ord", SidebarSearchMode::Auto);
    assert!(text.matches_table("public", "orders"));
    assert!(!text.matches_table("audit", "orders"));
    assert_eq!(text.highlight_spans("orders"), Some(vec![(0, 3)]));

    // Fuzzy fallback when substring does not match
    let fuzzy = SidebarQueryMatcher::compile("oitm", SidebarSearchMode::Auto);
    assert!(fuzzy.matches_table("main", "order_items"));
    assert!(!fuzzy.matches_table("main", "customers"));
    assert!(fuzzy.highlight_spans("order_items").is_some());

    // Regex auto-detected via metacharacters or /pattern/
    let regex_meta = SidebarQueryMatcher::compile("^ord.*s$", SidebarSearchMode::Auto);
    assert!(regex_meta.regex_error.is_none());
    assert!(regex_meta.matches_table("main", "orders"));
    assert!(regex_meta.matches_table("main", "order_items"));
    assert!(!regex_meta.matches_table("main", "customers"));

    let regex_slash = SidebarQueryMatcher::compile("/^cust/", SidebarSearchMode::Auto);
    assert!(regex_slash.regex_error.is_none());
    assert!(regex_slash.matches_table("main", "customers"));
    assert!(!regex_slash.matches_table("main", "orders"));

    let bad_regex = SidebarQueryMatcher::compile("[unclosed", SidebarSearchMode::Auto);
    assert!(bad_regex.regex_error.is_some());
}
