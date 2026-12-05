use super::*;

#[test]
fn tokenizes_basic_query_and_preserves_byte_coverage() {
    let sql = "SELECT COUNT(id), 'abc', 42 FROM users;";
    let tokens = tokenize_sql(sql, SqlSyntaxDialect::Postgres);

    let mut cursor = 0usize;
    for tok in &tokens {
        assert_eq!(tok.range.0, cursor);
        assert!(tok.range.1 > tok.range.0);
        cursor = tok.range.1;
    }
    assert_eq!(cursor, sql.len());

    let kinds: Vec<(SqlTokenKind, &str)> = tokens
        .iter()
        .filter(|t| t.kind != SqlTokenKind::Whitespace)
        .map(|t| (t.kind, &sql[t.range.0..t.range.1]))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (SqlTokenKind::Keyword, "SELECT"),
            (SqlTokenKind::Function, "COUNT"),
            (SqlTokenKind::Punctuation, "("),
            (SqlTokenKind::Identifier, "id"),
            (SqlTokenKind::Punctuation, ")"),
            (SqlTokenKind::Punctuation, ","),
            (SqlTokenKind::String, "'abc'"),
            (SqlTokenKind::Punctuation, ","),
            (SqlTokenKind::Number, "42"),
            (SqlTokenKind::Keyword, "FROM"),
            (SqlTokenKind::Identifier, "users"),
            (SqlTokenKind::Punctuation, ";"),
        ]
    );
}

#[test]
fn postgres_nested_comments_and_dollar_quotes_tokenize_correctly() {
    let sql = "/* outer /* inner */ still comment */ SELECT $tag$hello 'world'$tag$, $$raw$$;";
    let tokens = tokenize_sql(sql, SqlSyntaxDialect::Postgres);

    assert_eq!(tokens[0].kind, SqlTokenKind::Comment);
    assert_eq!(
        &sql[tokens[0].range.0..tokens[0].range.1],
        "/* outer /* inner */ still comment */"
    );

    let dollar_tokens: Vec<&str> = tokens
        .iter()
        .filter(|t| t.kind == SqlTokenKind::DollarQuote)
        .map(|t| &sql[t.range.0..t.range.1])
        .collect();
    assert_eq!(dollar_tokens, vec!["$tag$hello 'world'$tag$", "$$raw$$"]);
}

#[test]
fn sqlite_ignores_dollar_quotes_and_supports_bracket_identifiers() {
    let sql = "SELECT [user id], 'it\\' FROM t;";
    let tokens = tokenize_sql(sql, SqlSyntaxDialect::SQLite);

    let non_ws: Vec<(SqlTokenKind, &str)> = tokens
        .iter()
        .filter(|t| t.kind != SqlTokenKind::Whitespace)
        .map(|t| (t.kind, &sql[t.range.0..t.range.1]))
        .collect();
    assert_eq!(non_ws[1], (SqlTokenKind::Identifier, "[user id]"));
    assert_eq!(non_ws[3], (SqlTokenKind::String, "'it\\'"));
}

#[test]
fn postgres_e_string_honors_backslash_escapes_while_standard_string_does_not() {
    let e_sql = "SELECT E'it\\'s ok', 'plain\\'";
    let tokens = tokenize_sql(e_sql, SqlSyntaxDialect::Postgres);
    let strings: Vec<&str> = tokens
        .iter()
        .filter(|t| t.kind == SqlTokenKind::String)
        .map(|t| &e_sql[t.range.0..t.range.1])
        .collect();
    assert_eq!(strings, vec!["'it\\'s ok'", "'plain\\'"]);
}

#[test]
fn generic_dialect_stops_block_comment_at_first_close() {
    let sql = "/* a /* b */ SELECT 1;";
    let tokens = tokenize_sql(sql, SqlSyntaxDialect::Generic);
    assert_eq!(tokens[0].kind, SqlTokenKind::Comment);
    assert_eq!(&sql[tokens[0].range.0..tokens[0].range.1], "/* a /* b */");
    assert!(tokens
        .iter()
        .any(|t| t.kind == SqlTokenKind::Keyword && &sql[t.range.0..t.range.1] == "SELECT"));
}

#[test]
fn scan_sql_diagnostics_reports_lint_rules_and_ignores_strings_and_comments() {
    let sql = "SELECT * , a AS dup, b AS dup FROM users, orders WHERE x = NULL ORDER BY 1;";
    let diags = scan_sql_diagnostics(sql, SqlSyntaxDialect::Postgres, &SqlLintRuleConfig::all_enabled());
    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
    assert!(codes.contains(&"lint.select-star"), "{codes:?}");
    assert!(codes.contains(&"lint.duplicate-alias"), "{codes:?}");
    assert!(codes.contains(&"lint.comma-join"), "{codes:?}");
    assert!(codes.contains(&"lint.null-compare"), "{codes:?}");
    assert!(codes.contains(&"lint.order-by-ordinal"), "{codes:?}");

    let null_diag = diags
        .iter()
        .find(|d| d.code == "lint.null-compare")
        .expect("null-compare diagnostic");
    assert_eq!(null_diag.fix.as_deref(), Some("IS NULL"));
    assert_eq!(&sql[null_diag.range.0..null_diag.range.1], "= NULL");

    // Same patterns inside string/comment must NOT trigger lint warnings.
    let safe_sql = "-- DELETE FROM users; x = NULL\nSELECT COUNT(*) FROM users WHERE note = '= NULL';";
    let safe_diags = scan_sql_diagnostics(safe_sql, SqlSyntaxDialect::Postgres, &SqlLintRuleConfig::all_enabled());
    assert!(safe_diags.is_empty(), "unexpected diagnostics: {safe_diags:?}");
}

#[test]
fn scan_sql_diagnostics_flags_unclosed_string_unmatched_paren_and_unsafe_mutations() {
    let diags = scan_sql_diagnostics(
        "DELETE FROM items; UPDATE items SET x = 1; SELECT ('abc",
        SqlSyntaxDialect::Postgres,
        &SqlLintRuleConfig::default(),
    );
    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
    assert!(codes.contains(&"lint.delete-no-where"), "{codes:?}");
    assert!(codes.contains(&"lint.update-no-where"), "{codes:?}");
    assert!(codes.contains(&"syntax.unclosed-string"), "{codes:?}");
    assert!(codes.contains(&"syntax.unmatched-delimiter"), "{codes:?}");
}
