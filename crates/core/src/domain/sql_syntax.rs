use std::collections::BTreeSet;

use crate::domain::connection::DriverType;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SqlSyntaxDialect {
    #[default]
    Postgres,
    SQLite,
    Generic,
}

impl SqlSyntaxDialect {
    pub fn from_driver(driver: DriverType) -> Self {
        match driver {
            DriverType::Postgres => Self::Postgres,
            DriverType::SQLite => Self::SQLite,
            DriverType::Mysql | DriverType::SqlServer | DriverType::Oracle => Self::Generic,
        }
    }

    pub fn from_driver_name(driver: &str) -> Self {
        let lower = driver.to_ascii_lowercase();
        if lower.contains("sqlite") {
            Self::SQLite
        } else if lower.contains("postgres") || lower.contains("pg") {
            Self::Postgres
        } else {
            Self::Generic
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlTokenKind {
    Keyword,
    Function,
    Type,
    Identifier,
    String,
    DollarQuote,
    Number,
    Comment,
    Operator,
    Punctuation,
    Whitespace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlSyntaxToken {
    pub range: (usize, usize),
    pub kind: SqlTokenKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlLintSeverity {
    Error,
    Warning,
    Information,
    Hint,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlLintRuleConfig {
    pub enabled: bool,
    pub select_star: bool,
    pub null_compare: bool,
    pub delete_no_where: bool,
    pub update_no_where: bool,
    pub order_by_ordinal: bool,
    pub comma_join: bool,
    pub duplicate_alias: bool,
    pub suppressed_codes: BTreeSet<String>,
}

impl Default for SqlLintRuleConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            select_star: false,
            null_compare: true,
            delete_no_where: true,
            update_no_where: true,
            order_by_ordinal: true,
            comma_join: true,
            duplicate_alias: true,
            suppressed_codes: BTreeSet::new(),
        }
    }
}

impl SqlLintRuleConfig {
    pub fn all_enabled() -> Self {
        Self {
            select_star: true,
            ..Self::default()
        }
    }

    pub fn allows(&self, code: &str) -> bool {
        if !self.enabled || self.suppressed_codes.contains(code) {
            return false;
        }
        match code {
            "lint.select-star" => self.select_star,
            "lint.null-compare" => self.null_compare,
            "lint.delete-no-where" => self.delete_no_where,
            "lint.update-no-where" => self.update_no_where,
            "lint.order-by-ordinal" => self.order_by_ordinal,
            "lint.comma-join" => self.comma_join,
            "lint.duplicate-alias" => self.duplicate_alias,
            _ => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlLintDiagnostic {
    pub range: (usize, usize),
    pub severity: SqlLintSeverity,
    pub code: String,
    pub message: String,
    pub fix: Option<String>,
}

impl SqlLintDiagnostic {
    fn new(
        range: (usize, usize),
        severity: SqlLintSeverity,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            range,
            severity,
            code: code.into(),
            message: message.into(),
            fix: None,
        }
    }

    fn with_fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }
}

const SQL_KEYWORDS: &[&str] = &[
    "SELECT",
    "FROM",
    "WHERE",
    "GROUP",
    "BY",
    "HAVING",
    "ORDER",
    "ASC",
    "DESC",
    "NULLS",
    "FIRST",
    "LAST",
    "LIMIT",
    "OFFSET",
    "JOIN",
    "INNER",
    "LEFT",
    "RIGHT",
    "FULL",
    "OUTER",
    "CROSS",
    "NATURAL",
    "ON",
    "USING",
    "UNION",
    "ALL",
    "INTERSECT",
    "EXCEPT",
    "INSERT",
    "INTO",
    "VALUES",
    "UPDATE",
    "SET",
    "DELETE",
    "TRUNCATE",
    "CREATE",
    "ALTER",
    "DROP",
    "TABLE",
    "VIEW",
    "INDEX",
    "SCHEMA",
    "DATABASE",
    "AS",
    "DISTINCT",
    "AND",
    "OR",
    "NOT",
    "IN",
    "IS",
    "NULL",
    "LIKE",
    "ILIKE",
    "BETWEEN",
    "EXISTS",
    "CASE",
    "WHEN",
    "THEN",
    "ELSE",
    "END",
    "CAST",
    "PRIMARY",
    "KEY",
    "FOREIGN",
    "REFERENCES",
    "CONSTRAINT",
    "CHECK",
    "UNIQUE",
    "DEFAULT",
    "CASCADE",
    "RESTRICT",
    "DEFERRABLE",
    "INITIALLY",
    "DEFERRED",
    "RETURNING",
    "WITH",
    "RECURSIVE",
    "PARTITION",
    "OVER",
    "WINDOW",
    "ROW",
    "ROWS",
    "RANGE",
    "PRECEDING",
    "FOLLOWING",
    "CURRENT",
    "UNBOUNDED",
    "COALESCE",
    "NULLIF",
    "BEGIN",
    "COMMIT",
    "ROLLBACK",
    "TRANSACTION",
    "SAVEPOINT",
    "RELEASE",
    "EXPLAIN",
    "ANALYZE",
    "PRAGMA",
    "VACUUM",
    "REINDEX",
    "ATTACH",
    "DETACH",
    "CONFLICT",
    "DO",
    "NOTHING",
];

const SQL_TYPES: &[&str] = &[
    "INT",
    "INTEGER",
    "BIGINT",
    "SMALLINT",
    "TINYINT",
    "NUMERIC",
    "DECIMAL",
    "REAL",
    "DOUBLE",
    "PRECISION",
    "FLOAT",
    "SERIAL",
    "BIGSERIAL",
    "VARCHAR",
    "CHAR",
    "CHARACTER",
    "VARYING",
    "TEXT",
    "BOOLEAN",
    "BOOL",
    "DATE",
    "TIME",
    "TIMESTAMP",
    "TIMESTAMPTZ",
    "INTERVAL",
    "UUID",
    "JSON",
    "JSONB",
    "BYTEA",
    "BLOB",
    "CLOB",
    "INET",
    "CIDR",
    "MACADDR",
];

const SQL_FUNCTIONS: &[&str] = &[
    "COUNT",
    "SUM",
    "AVG",
    "MIN",
    "MAX",
    "ROUND",
    "CEIL",
    "FLOOR",
    "ABS",
    "LOWER",
    "UPPER",
    "TRIM",
    "LTRIM",
    "RTRIM",
    "LENGTH",
    "SUBSTRING",
    "SUBSTR",
    "REPLACE",
    "CONCAT",
    "POSITION",
    "STRPOS",
    "NOW",
    "CURRENT_DATE",
    "CURRENT_TIME",
    "CURRENT_TIMESTAMP",
    "DATE_TRUNC",
    "AGE",
    "EXTRACT",
    "TO_CHAR",
    "TO_DATE",
    "TO_TIMESTAMP",
    "TO_NUMBER",
    "ROW_NUMBER",
    "RANK",
    "DENSE_RANK",
    "PERCENT_RANK",
    "CUME_DIST",
    "NTILE",
    "LAG",
    "LEAD",
    "FIRST_VALUE",
    "LAST_VALUE",
    "NTH_VALUE",
    "ARRAY_AGG",
    "STRING_AGG",
    "GROUP_CONCAT",
    "JSON_AGG",
    "JSON_OBJECT",
    "JSONB_BUILD_OBJECT",
    "GEN_RANDOM_UUID",
    "MD5",
    "SHA256",
];

pub fn tokenize_sql(text: &str, dialect: SqlSyntaxDialect) -> Vec<SqlSyntaxToken> {
    tokenize_internal(text, dialect).0
}

fn tokenize_internal(text: &str, dialect: SqlSyntaxDialect) -> (Vec<SqlSyntaxToken>, Vec<usize>) {
    let mut tokens = Vec::new();
    let mut unclosed_strings = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let (token, closed) = next_token(text, bytes, i, dialect);
        if !closed && token.kind == SqlTokenKind::String {
            unclosed_strings.push(token.range.0);
        }
        i = token.range.1;
        tokens.push(token);
    }

    (tokens, unclosed_strings)
}

fn next_token(text: &str, bytes: &[u8], start: usize, dialect: SqlSyntaxDialect) -> (SqlSyntaxToken, bool) {
    if let Some(res) = next_comment_or_whitespace(bytes, start, dialect) {
        return (res, true);
    }
    if let Some(res) = next_literal_token(text, bytes, start, dialect) {
        return res;
    }
    (next_word_or_symbol(text, bytes, start, dialect), true)
}

fn next_comment_or_whitespace(bytes: &[u8], start: usize, dialect: SqlSyntaxDialect) -> Option<SqlSyntaxToken> {
    let b = bytes[start];
    if b.is_ascii_whitespace() {
        return Some(scan_whitespace(bytes, start));
    }
    if b == b'-' && bytes.get(start + 1) == Some(&b'-') {
        return Some(scan_line_comment(bytes, start));
    }
    if b == b'/' && bytes.get(start + 1) == Some(&b'*') {
        return Some(scan_block_comment(bytes, start, dialect));
    }
    None
}

fn next_literal_token(
    text: &str,
    bytes: &[u8],
    start: usize,
    dialect: SqlSyntaxDialect,
) -> Option<(SqlSyntaxToken, bool)> {
    let b = bytes[start];
    if dialect != SqlSyntaxDialect::SQLite && b == b'$' {
        if let Some(tok) = scan_dollar_quote(text, bytes, start) {
            return Some((tok, true));
        }
    }
    if b == b'\'' {
        return Some(scan_string(bytes, start, dialect));
    }
    if b.is_ascii_digit() || (b == b'.' && bytes.get(start + 1).is_some_and(u8::is_ascii_digit)) {
        return Some((scan_number(bytes, start), true));
    }
    None
}

fn next_word_or_symbol(text: &str, bytes: &[u8], start: usize, dialect: SqlSyntaxDialect) -> SqlSyntaxToken {
    let b = bytes[start];
    if b == b'"' || b == b'`' || (b == b'[' && dialect == SqlSyntaxDialect::SQLite) {
        return scan_quoted_identifier(bytes, start, b);
    }
    if b.is_ascii_alphabetic() || b == b'_' || b >= 128 {
        return scan_word(text, bytes, start);
    }
    if matches!(b, b';' | b',' | b'(' | b')' | b'[' | b']' | b'{' | b'}') {
        return SqlSyntaxToken {
            range: (start, start + 1),
            kind: SqlTokenKind::Punctuation,
        };
    }
    scan_operator(bytes, start)
}

fn scan_whitespace(bytes: &[u8], mut i: usize) -> SqlSyntaxToken {
    let start = i;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Whitespace,
    }
}

fn scan_line_comment(bytes: &[u8], start: usize) -> SqlSyntaxToken {
    let mut i = start + 2;
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Comment,
    }
}

fn scan_block_comment(bytes: &[u8], start: usize, dialect: SqlSyntaxDialect) -> SqlSyntaxToken {
    let mut depth = 1usize;
    let mut i = start + 2;
    while i < bytes.len() && depth > 0 {
        let pair = bytes.get(i..i + 2);
        if pair == Some(b"*/") {
            depth -= 1;
            i += 2;
        } else if dialect == SqlSyntaxDialect::Postgres && pair == Some(b"/*") {
            depth += 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Comment,
    }
}

fn scan_dollar_quote(text: &str, bytes: &[u8], start: usize) -> Option<SqlSyntaxToken> {
    let tag_end = bytes[start + 1..].iter().position(|&x| x == b'$')?;
    let tag = text.get(start..=start + 1 + tag_end)?;
    let valid_tag = tag == "$$" || tag[1..tag.len() - 1].chars().all(|c| c.is_alphanumeric() || c == '_');
    if !valid_tag {
        return None;
    }
    let after_tag = start + tag.len();
    let end = match text[after_tag..].find(tag) {
        Some(close_idx) => after_tag + close_idx + tag.len(),
        None => bytes.len(),
    };
    Some(SqlSyntaxToken {
        range: (start, end),
        kind: SqlTokenKind::DollarQuote,
    })
}

fn scan_string(bytes: &[u8], start: usize, dialect: SqlSyntaxDialect) -> (SqlSyntaxToken, bool) {
    let escapes = string_escapes_active(bytes, start, dialect);
    let mut i = start + 1;
    let mut closed = false;
    while i < bytes.len() {
        if escapes && bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == b'\'' {
            i += 1;
            if i < bytes.len() && bytes[i] == b'\'' {
                i += 1;
                continue;
            }
            closed = true;
            break;
        }
        i += 1;
    }
    (
        SqlSyntaxToken {
            range: (start, i),
            kind: SqlTokenKind::String,
        },
        closed,
    )
}

fn scan_quoted_identifier(bytes: &[u8], start: usize, open: u8) -> SqlSyntaxToken {
    let close = if open == b'[' { b']' } else { open };
    let mut i = start + 1;
    while i < bytes.len() && bytes[i] != close {
        i += 1;
    }
    if i < bytes.len() {
        i += 1;
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Identifier,
    }
}

fn scan_number(bytes: &[u8], start: usize) -> SqlSyntaxToken {
    let mut i = start;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'.' | b'e' | b'E' | b'_')) {
        i += 1;
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Number,
    }
}

fn scan_word(text: &str, bytes: &[u8], start: usize) -> SqlSyntaxToken {
    let mut i = start;
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_alphanumeric() || c == b'_' || c == b'$' || c >= 128 {
            i += 1;
        } else {
            break;
        }
    }
    let upper = text[start..i].to_ascii_uppercase();
    let kind = classify_word(&upper);
    SqlSyntaxToken {
        range: (start, i),
        kind,
    }
}

fn classify_word(upper: &str) -> SqlTokenKind {
    if SQL_KEYWORDS.contains(&upper) {
        SqlTokenKind::Keyword
    } else if SQL_TYPES.contains(&upper) {
        SqlTokenKind::Type
    } else if SQL_FUNCTIONS.contains(&upper) {
        SqlTokenKind::Function
    } else {
        SqlTokenKind::Identifier
    }
}

fn scan_operator(bytes: &[u8], start: usize) -> SqlSyntaxToken {
    let mut i = start + 1;
    while i < bytes.len()
        && matches!(
            bytes[i],
            b'=' | b'<' | b'>' | b'!' | b'+' | b'-' | b'*' | b'/' | b'%' | b':' | b'|' | b'&' | b'~' | b'^'
        )
    {
        i += 1;
    }
    SqlSyntaxToken {
        range: (start, i),
        kind: SqlTokenKind::Operator,
    }
}

fn is_identifier_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 128
}

fn string_escapes_active(bytes: &[u8], string_start: usize, dialect: SqlSyntaxDialect) -> bool {
    match dialect {
        SqlSyntaxDialect::SQLite => false,
        SqlSyntaxDialect::Generic => true,
        SqlSyntaxDialect::Postgres => {
            string_start >= 1
                && matches!(bytes[string_start - 1], b'E' | b'e')
                && (string_start < 2 || !is_identifier_byte(bytes[string_start - 2]))
        }
    }
}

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

#[cfg(test)]
#[path = "tests/sql_syntax_tests.rs"]
mod tests;
