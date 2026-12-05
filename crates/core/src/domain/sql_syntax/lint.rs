//! Static SQL syntax & lint diagnostics scanner.

use super::lexer::tokenize_internal;
use super::{SqlLintDiagnostic, SqlLintRuleConfig, SqlLintSeverity, SqlSyntaxDialect, SqlSyntaxToken, SqlTokenKind};

pub fn scan_sql_diagnostics(
    sql: &str,
    dialect: SqlSyntaxDialect,
    config: &SqlLintRuleConfig,
) -> Vec<SqlLintDiagnostic> {
    if sql.trim().is_empty() {
        return Vec::new();
    }
    let (tokens, unclosed_strings) = tokenize_internal(sql, dialect);
    let mut diagnostics = Vec::new();

    for offset in unclosed_strings {
        diagnostics.push(SqlLintDiagnostic::new(
            (offset, sql.len()),
            SqlLintSeverity::Error,
            "syntax.unclosed-string",
            "Unclosed string literal",
        ));
    }

    collect_delimiter_diagnostics(sql, &tokens, &mut diagnostics);

    if config.enabled {
        let code_tokens: Vec<&SqlSyntaxToken> = tokens
            .iter()
            .filter(|t| !matches!(t.kind, SqlTokenKind::Whitespace | SqlTokenKind::Comment))
            .collect();
        for statement in split_statement_tokens(sql, &code_tokens) {
            lint_statement(sql, statement, config, &mut diagnostics);
        }
    }

    diagnostics
}

fn collect_delimiter_diagnostics(sql: &str, tokens: &[SqlSyntaxToken], diagnostics: &mut Vec<SqlLintDiagnostic>) {
    let mut stack: Vec<(char, usize)> = Vec::new();
    for token in tokens {
        if token.kind != SqlTokenKind::Punctuation {
            continue;
        }
        let Some(ch) = sql[token.range.0..token.range.1].chars().next() else {
            continue;
        };
        match ch {
            '(' | '[' => stack.push((ch, token.range.0)),
            ')' | ']' => check_closing_delimiter(&mut stack, ch, token.range, diagnostics),
            _ => {}
        }
    }
    for (ch, offset) in stack {
        diagnostics.push(SqlLintDiagnostic::new(
            (offset, offset + 1),
            SqlLintSeverity::Warning,
            "syntax.unmatched-delimiter",
            format!("Unmatched delimiter {ch}"),
        ));
    }
}

fn check_closing_delimiter(
    stack: &mut Vec<(char, usize)>,
    ch: char,
    range: (usize, usize),
    diagnostics: &mut Vec<SqlLintDiagnostic>,
) {
    let expected = stack.last().map(|(open, _)| if *open == '(' { ')' } else { ']' });
    if expected == Some(ch) {
        stack.pop();
        return;
    }
    let msg = match expected {
        Some(exp) => format!("Mismatched delimiter {ch}: expected {exp}"),
        None => format!("Unmatched delimiter {ch}"),
    };
    diagnostics.push(SqlLintDiagnostic::new(
        range,
        SqlLintSeverity::Warning,
        "syntax.unmatched-delimiter",
        msg,
    ));
}

fn split_statement_tokens<'a>(sql: &str, tokens: &'a [&'a SqlSyntaxToken]) -> Vec<&'a [&'a SqlSyntaxToken]> {
    let mut statements = Vec::new();
    let mut start = 0usize;
    for (idx, token) in tokens.iter().enumerate() {
        if token.kind == SqlTokenKind::Punctuation && &sql[token.range.0..token.range.1] == ";" {
            if idx > start {
                statements.push(&tokens[start..idx]);
            }
            start = idx + 1;
        }
    }
    if start < tokens.len() {
        statements.push(&tokens[start..]);
    }
    statements
}

fn lint_statement(sql: &str, tokens: &[&SqlSyntaxToken], config: &SqlLintRuleConfig, out: &mut Vec<SqlLintDiagnostic>) {
    if config.allows("lint.select-star") {
        check_select_star(sql, tokens, out);
    }
    if config.allows("lint.null-compare") {
        check_null_compare(sql, tokens, out);
    }
    if config.allows("lint.delete-no-where") {
        check_mutation_no_where(sql, tokens, "DELETE", "lint.delete-no-where", out);
    }
    if config.allows("lint.update-no-where") {
        check_mutation_no_where(sql, tokens, "UPDATE", "lint.update-no-where", out);
    }
    if config.allows("lint.order-by-ordinal") {
        check_order_by_ordinal(sql, tokens, out);
    }
    if config.allows("lint.comma-join") {
        check_comma_join(sql, tokens, out);
    }
    if config.allows("lint.duplicate-alias") {
        check_duplicate_alias(sql, tokens, out);
    }
}

fn token_upper(sql: &str, token: &SqlSyntaxToken) -> String {
    sql[token.range.0..token.range.1].to_ascii_uppercase()
}

fn is_keyword(sql: &str, token: &SqlSyntaxToken, kw: &str) -> bool {
    token.kind == SqlTokenKind::Keyword && sql[token.range.0..token.range.1].eq_ignore_ascii_case(kw)
}

fn token_text<'a>(sql: &'a str, token: &SqlSyntaxToken) -> &'a str {
    &sql[token.range.0..token.range.1]
}

fn paren_step(sql: &str, token: &SqlSyntaxToken, depth: usize) -> usize {
    if token.kind != SqlTokenKind::Punctuation {
        return depth;
    }
    match token_text(sql, token) {
        "(" => depth + 1,
        ")" => depth.saturating_sub(1),
        _ => depth,
    }
}

fn check_select_star(sql: &str, tokens: &[&SqlSyntaxToken], out: &mut Vec<SqlLintDiagnostic>) {
    let mut idx = 0usize;
    while idx < tokens.len() {
        if !is_keyword(sql, tokens[idx], "SELECT") {
            idx += 1;
            continue;
        }
        if let Some(star_range) = find_top_level_star_before_from(sql, &tokens[idx + 1..]) {
            out.push(SqlLintDiagnostic::new(
                star_range,
                SqlLintSeverity::Warning,
                "lint.select-star",
                "SELECT * makes column contracts brittle; prefer an explicit column list",
            ));
        }
        idx += 1;
    }
}

fn find_top_level_star_before_from(sql: &str, after_select: &[&SqlSyntaxToken]) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut candidate = None;
    for token in after_select {
        depth = paren_step(sql, token, depth);
        if depth > 0 {
            continue;
        }
        if is_keyword(sql, token, "FROM") {
            return candidate;
        }
        if token.kind == SqlTokenKind::Operator && token_text(sql, token) == "*" {
            candidate = candidate.or(Some(token.range));
        }
    }
    None
}

fn check_null_compare(sql: &str, tokens: &[&SqlSyntaxToken], out: &mut Vec<SqlLintDiagnostic>) {
    for pair in tokens.windows(2) {
        let (op, rhs) = (pair[0], pair[1]);
        if op.kind != SqlTokenKind::Operator || !is_keyword(sql, rhs, "NULL") {
            continue;
        }
        let op_str = token_text(sql, op);
        let suggestion = match op_str {
            "=" => "IS NULL",
            "!=" | "<>" => "IS NOT NULL",
            _ => continue,
        };
        let raw_span = &sql[op.range.0..rhs.range.1];
        out.push(
            SqlLintDiagnostic::new(
                (op.range.0, rhs.range.1),
                SqlLintSeverity::Warning,
                "lint.null-compare",
                format!("Comparing with NULL using {raw_span} is always unknown; use {suggestion}"),
            )
            .with_fix(suggestion),
        );
    }
}

fn check_mutation_no_where(
    sql: &str,
    tokens: &[&SqlSyntaxToken],
    verb: &str,
    code: &str,
    out: &mut Vec<SqlLintDiagnostic>,
) {
    let Some(first) = tokens.first() else {
        return;
    };
    if !is_keyword(sql, first, verb) {
        return;
    }
    if tokens.iter().any(|t| is_keyword(sql, t, "WHERE")) {
        return;
    }
    let message = if verb == "DELETE" {
        "DELETE without WHERE will remove every row"
    } else {
        "UPDATE without WHERE will affect every row"
    };
    out.push(SqlLintDiagnostic::new(
        first.range,
        SqlLintSeverity::Warning,
        code,
        message,
    ));
}

fn check_order_by_ordinal(sql: &str, tokens: &[&SqlSyntaxToken], out: &mut Vec<SqlLintDiagnostic>) {
    let mut idx = 0usize;
    while idx + 2 < tokens.len() {
        if is_keyword(sql, tokens[idx], "ORDER") && is_keyword(sql, tokens[idx + 1], "BY") {
            let mut cursor = idx + 2;
            while cursor < tokens.len() {
                let tok = tokens[cursor];
                if tok.kind == SqlTokenKind::Number {
                    out.push(SqlLintDiagnostic::new(
                        tok.range,
                        SqlLintSeverity::Warning,
                        "lint.order-by-ordinal",
                        "ORDER BY ordinal is brittle; prefer an explicit column or expression",
                    ));
                    return;
                }
                if tok.kind == SqlTokenKind::Punctuation && token_text(sql, tok) == "," {
                    cursor += 1;
                    continue;
                }
                if is_keyword(sql, tok, "ASC") || is_keyword(sql, tok, "DESC") {
                    cursor += 1;
                    continue;
                }
                break;
            }
        }
        idx += 1;
    }
}

fn check_comma_join(sql: &str, tokens: &[&SqlSyntaxToken], out: &mut Vec<SqlLintDiagnostic>) {
    let mut idx = 0usize;
    while idx < tokens.len() {
        if is_keyword(sql, tokens[idx], "FROM") {
            if let Some(comma_range) = find_comma_in_from_clause(sql, &tokens[idx + 1..]) {
                out.push(SqlLintDiagnostic::new(
                    comma_range,
                    SqlLintSeverity::Warning,
                    "lint.comma-join",
                    "Comma join may produce a cartesian product; prefer explicit JOIN … ON",
                ));
            }
        }
        idx += 1;
    }
}

fn find_comma_in_from_clause(sql: &str, after_from: &[&SqlSyntaxToken]) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut saw_table = false;
    let mut comma_candidate = None;

    for token in after_from {
        depth = paren_step(sql, token, depth);
        if depth > 0 {
            continue;
        }
        if is_from_clause_terminator(sql, token) {
            break;
        }
        if is_keyword(sql, token, "JOIN") {
            return None;
        }
        if token.kind == SqlTokenKind::Punctuation && token_text(sql, token) == "," && saw_table {
            comma_candidate = comma_candidate.or(Some(token.range));
        } else if token.kind == SqlTokenKind::Identifier {
            saw_table = true;
        }
    }
    comma_candidate
}

fn is_from_clause_terminator(sql: &str, token: &SqlSyntaxToken) -> bool {
    const TERMINATORS: &[&str] = &[
        "WHERE",
        "GROUP",
        "HAVING",
        "ORDER",
        "LIMIT",
        "OFFSET",
        "UNION",
        "INTERSECT",
        "EXCEPT",
        "RETURNING",
        "SET",
        "WINDOW",
    ];
    token.kind == SqlTokenKind::Keyword && TERMINATORS.contains(&token_upper(sql, token).as_str())
}

fn check_duplicate_alias(sql: &str, tokens: &[&SqlSyntaxToken], out: &mut Vec<SqlLintDiagnostic>) {
    let mut idx = 0usize;
    while idx < tokens.len() {
        if is_keyword(sql, tokens[idx], "SELECT") {
            idx += 1 + collect_duplicate_aliases(sql, &tokens[idx + 1..], out);
        } else {
            idx += 1;
        }
    }
}

fn collect_duplicate_aliases(sql: &str, after_select: &[&SqlSyntaxToken], out: &mut Vec<SqlLintDiagnostic>) -> usize {
    let mut depth = 0usize;
    let mut seen: Vec<String> = Vec::new();
    for (offset, tok) in after_select.iter().enumerate() {
        depth = paren_step(sql, tok, depth);
        if depth > 0 {
            continue;
        }
        if is_keyword(sql, tok, "FROM") || is_from_clause_terminator(sql, tok) {
            return offset + 1;
        }
        if !is_keyword(sql, tok, "AS") {
            continue;
        }
        let Some(alias_tok) = after_select.get(offset + 1) else {
            continue;
        };
        if alias_tok.kind != SqlTokenKind::Identifier {
            continue;
        }
        let key = normalized_alias_key(token_text(sql, alias_tok));
        if seen.contains(&key) {
            out.push(SqlLintDiagnostic::new(
                alias_tok.range,
                SqlLintSeverity::Warning,
                "lint.duplicate-alias",
                format!("Duplicate projection alias `{key}`"),
            ));
        } else {
            seen.push(key);
        }
    }
    after_select.len()
}

fn normalized_alias_key(raw: &str) -> String {
    raw.trim_matches(|c| matches!(c, '"' | '`' | '[' | ']'))
        .to_ascii_lowercase()
}
