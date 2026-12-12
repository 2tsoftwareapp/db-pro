use std::collections::HashSet;

use db_pro_protocol::UiSchemaSummary;
use lsp_types::{CompletionItem, CompletionItemKind};

use super::lexical::matches_prefix;

pub(super) const MAX_COMPLETIONS: usize = 100;
const SQL_KEYWORDS: &[&str] = &[
    "SELECT",
    "FROM",
    "WHERE",
    "JOIN",
    "LEFT JOIN",
    "RIGHT JOIN",
    "FULL JOIN",
    "INNER JOIN",
    "ON",
    "AS",
    "WITH",
    "DISTINCT",
    "GROUP BY",
    "HAVING",
    "ORDER BY",
    "LIMIT",
    "OFFSET",
    "UNION",
    "UNION ALL",
    "INSERT INTO",
    "VALUES",
    "UPDATE",
    "SET",
    "DELETE FROM",
    "RETURNING",
    "CREATE TABLE",
    "ALTER TABLE",
    "DROP TABLE",
    "AND",
    "OR",
    "NOT",
    "NULL",
    "IS NULL",
    "IS NOT NULL",
    "IN",
    "EXISTS",
    "LIKE",
    "BETWEEN",
    "CASE",
    "WHEN",
    "THEN",
    "ELSE",
    "END",
    "ASC",
    "DESC",
    "COUNT",
    "SUM",
    "AVG",
    "MIN",
    "MAX",
    "COALESCE",
    "CURRENT_DATE",
    "CURRENT_TIMESTAMP",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TableAlias {
    pub(super) alias: String,
    pub(super) schema: Option<String>,
    pub(super) table: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CteDefinition {
    pub(super) name: String,
    pub(super) columns: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct StatementRefs {
    pub(super) aliases: Vec<TableAlias>,
    pub(super) ctes: Vec<CteDefinition>,
}

pub(super) fn extract_statement_refs(statement: &str) -> StatementRefs {
    let tokens = sql_word_tokens(statement);
    let ctes = extract_ctes(statement, &tokens);
    let aliases = extract_aliases(&tokens);
    StatementRefs { aliases, ctes }
}

pub(super) fn resolve_table_ref(statement: &str, identifier: &str) -> Option<(Option<String>, String)> {
    let refs = extract_statement_refs(statement);
    let target = refs
        .aliases
        .iter()
        .find(|alias| alias.alias.eq_ignore_ascii_case(identifier))
        .or_else(|| {
            refs.aliases
                .iter()
                .find(|alias| alias.table.eq_ignore_ascii_case(identifier))
        })?;
    Some((target.schema.clone(), target.table.clone()))
}

pub(super) fn push_tables(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    schema: &UiSchemaSummary,
    schema_filter: Option<&str>,
    prefix: &str,
) {
    for table in &schema.table_details {
        if schema_filter.is_some_and(|filter| !table.schema.eq_ignore_ascii_case(filter))
            || !matches_prefix(&table.name, prefix)
        {
            continue;
        }
        push_item(
            items,
            seen,
            &table.name,
            &table.name,
            CompletionItemKind::CLASS,
            format!("Table · {}", table.schema),
            10,
        );
    }
    for view in &schema.views {
        if schema_filter.is_some_and(|filter| !view.schema.eq_ignore_ascii_case(filter))
            || !matches_prefix(&view.name, prefix)
        {
            continue;
        }
        push_item(
            items,
            seen,
            &view.name,
            &view.name,
            CompletionItemKind::INTERFACE,
            format!("View · {}", view.schema),
            15,
        );
    }
}

pub(super) fn push_ctes(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    refs: &StatementRefs,
    prefix: &str,
) {
    for cte in &refs.ctes {
        if matches_prefix(&cte.name, prefix) {
            push_item(
                items,
                seen,
                &cte.name,
                &cte.name,
                CompletionItemKind::STRUCT,
                "CTE".to_owned(),
                6,
            );
        }
    }
}

pub(super) fn push_aliases(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    refs: &StatementRefs,
    prefix: &str,
) {
    for alias in &refs.aliases {
        if matches_prefix(&alias.alias, prefix) {
            let target = match &alias.schema {
                Some(s) => format!("{s}.{}", alias.table),
                None => alias.table.clone(),
            };
            push_item(
                items,
                seen,
                &alias.alias,
                &alias.alias,
                CompletionItemKind::VARIABLE,
                format!("Alias · {target}"),
                8,
            );
        }
    }
}

pub(super) fn push_qualified_columns(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    schema: &UiSchemaSummary,
    refs: &StatementRefs,
    qualifier: &str,
    prefix: &str,
) {
    if let Some(cte) = refs.ctes.iter().find(|c| c.name.eq_ignore_ascii_case(qualifier)) {
        for col in &cte.columns {
            if matches_prefix(col, prefix) {
                push_item(
                    items,
                    seen,
                    col,
                    col,
                    CompletionItemKind::FIELD,
                    format!("{} · CTE column", cte.name),
                    9,
                );
            }
        }
    }
    let resolved = refs
        .aliases
        .iter()
        .find(|alias| alias.alias.eq_ignore_ascii_case(qualifier))
        .map(|alias| (alias.schema.as_deref(), alias.table.as_str()));

    let (schema_name, table_name) = resolved.unwrap_or_else(|| {
        qualifier
            .split_once('.')
            .map_or((None, qualifier), |(schema, table)| (Some(schema), table))
    });

    for table in &schema.table_details {
        if table.name.eq_ignore_ascii_case(table_name)
            && schema_name.is_none_or(|schema_n| table.schema.eq_ignore_ascii_case(schema_n))
        {
            for column in &table.columns {
                push_column(items, seen, column, &table.name, prefix, 10);
            }
        }
    }
}

pub(super) fn push_referenced_columns(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    schema: &UiSchemaSummary,
    refs: &StatementRefs,
    prefix: &str,
) {
    for cte in &refs.ctes {
        for col in &cte.columns {
            if matches_prefix(col, prefix) {
                push_item(
                    items,
                    seen,
                    col,
                    col,
                    CompletionItemKind::FIELD,
                    format!("{} · CTE", cte.name),
                    11,
                );
            }
        }
    }
    for alias in &refs.aliases {
        for table in &schema.table_details {
            if table.name.eq_ignore_ascii_case(&alias.table)
                && alias
                    .schema
                    .as_deref()
                    .is_none_or(|s| table.schema.eq_ignore_ascii_case(s))
            {
                for column in &table.columns {
                    push_column(items, seen, column, &table.name, prefix, 12);
                }
            }
        }
    }
}

pub(super) fn push_fk_join_suggestions(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    schema: &UiSchemaSummary,
    refs: &StatementRefs,
    on_clause: bool,
    prefix: &str,
) {
    if refs.aliases.is_empty() {
        return;
    }
    for table in &schema.table_details {
        let table_alias = find_table_alias(refs, &table.schema, &table.name);
        for fk in &table.foreign_keys {
            let (Some(from_col), Some(to_col)) = (fk.from_columns.first(), fk.to_columns.first()) else {
                continue;
            };
            let target_alias = find_table_alias(refs, &fk.to_schema, &fk.to_table);
            if on_clause {
                if let (Some(left), Some(right)) = (&table_alias, &target_alias) {
                    let expr = format!("{left}.{from_col} = {right}.{to_col}");
                    if matches_prefix(&expr, prefix) {
                        push_item(
                            items,
                            seen,
                            &expr,
                            &expr,
                            CompletionItemKind::SNIPPET,
                            format!("FK join · {}", fk.name),
                            4,
                        );
                    }
                }
            } else {
                push_join_target_snippet(
                    items,
                    seen,
                    (&table_alias, &table.name, from_col),
                    (&target_alias, &fk.to_table, to_col),
                    (&fk.name, prefix),
                );
            }
        }
    }
}

fn push_join_target_snippet(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    from: (&Option<String>, &str, &str),
    to: (&Option<String>, &str, &str),
    meta: (&str, &str),
) {
    let (from_alias, from_table, from_col) = from;
    let (to_alias, to_table, to_col) = to;
    let (fk_name, prefix) = meta;

    if let (Some(src), None) = (from_alias, to_alias) {
        let snippet = format!("{to_table} ON {to_table}.{to_col} = {src}.{from_col}");
        if matches_prefix(to_table, prefix) || matches_prefix(&snippet, prefix) {
            push_item(
                items,
                seen,
                &snippet,
                &snippet,
                CompletionItemKind::SNIPPET,
                format!("FK join · {fk_name}"),
                5,
            );
        }
    } else if let (None, Some(dst)) = (from_alias, to_alias) {
        let snippet = format!("{from_table} ON {from_table}.{from_col} = {dst}.{to_col}");
        if matches_prefix(from_table, prefix) || matches_prefix(&snippet, prefix) {
            push_item(
                items,
                seen,
                &snippet,
                &snippet,
                CompletionItemKind::SNIPPET,
                format!("FK join · {fk_name}"),
                5,
            );
        }
    }
}

fn find_table_alias(refs: &StatementRefs, schema: &str, table: &str) -> Option<String> {
    refs.aliases
        .iter()
        .find(|a| {
            a.table.eq_ignore_ascii_case(table) && a.schema.as_deref().is_none_or(|s| s.eq_ignore_ascii_case(schema))
        })
        .map(|a| a.alias.clone())
}

pub(super) fn push_columns(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    schema: &UiSchemaSummary,
    active_schema: Option<&str>,
    prefix: &str,
) {
    for table in &schema.table_details {
        if active_schema.is_some_and(|active| !table.schema.eq_ignore_ascii_case(active)) {
            continue;
        }
        for column in &table.columns {
            push_column(items, seen, column, &table.name, prefix, 20);
        }
    }
}

pub(super) fn push_schemas(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    schema: &UiSchemaSummary,
    prefix: &str,
) {
    for name in &schema.schemas {
        if matches_prefix(name, prefix) {
            push_item(
                items,
                seen,
                name,
                name,
                CompletionItemKind::MODULE,
                "Schema".to_owned(),
                5,
            );
        }
    }
}

pub(super) fn push_functions(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    schema: &UiSchemaSummary,
    active_schema: Option<&str>,
    prefix: &str,
) {
    for function in &schema.functions {
        if active_schema.is_some_and(|active| !function.schema.eq_ignore_ascii_case(active))
            || !matches_prefix(&function.name, prefix)
        {
            continue;
        }
        push_item(
            items,
            seen,
            &function.name,
            &function.name,
            CompletionItemKind::FUNCTION,
            format!("{} · {}", function.schema, function.data_type),
            25,
        );
    }
}

pub(super) fn push_column(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    column: &db_pro_protocol::UiSchemaColumn,
    table: &str,
    prefix: &str,
    rank: usize,
) {
    if !matches_prefix(&column.name, prefix) {
        return;
    }
    push_item(
        items,
        seen,
        &column.name,
        &column.name,
        CompletionItemKind::FIELD,
        format!("{table} · {}", column.data_type),
        rank,
    );
}

pub(super) fn push_keywords(items: &mut Vec<CompletionItem>, seen: &mut HashSet<String>, prefix: &str) {
    for keyword in SQL_KEYWORDS {
        if matches_prefix(keyword, prefix) {
            push_item(
                items,
                seen,
                keyword,
                keyword,
                CompletionItemKind::KEYWORD,
                "SQL keyword".to_owned(),
                30,
            );
        }
    }
}

pub(super) fn push_item(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    label: &str,
    insert_text: &str,
    kind: CompletionItemKind,
    detail: String,
    rank: usize,
) {
    if items.len() >= MAX_COMPLETIONS || !seen.insert(insert_text.to_lowercase()) {
        return;
    }
    items.push(CompletionItem {
        label: label.to_owned(),
        insert_text: Some(insert_text.to_owned()),
        kind: Some(kind),
        detail: Some(detail),
        filter_text: Some(label.to_owned()),
        sort_text: Some(format!("{rank:02}-{label}")),
        ..Default::default()
    });
}

#[derive(Debug, Clone)]
struct WordTok {
    text: String,
    start: usize,
    end: usize,
}

fn sql_word_tokens(sql: &str) -> Vec<WordTok> {
    let mut tokens = Vec::new();
    let bytes = sql.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = bytes[i];
        if ch == b'-' && bytes.get(i + 1) == Some(&b'-') {
            i = skip_to_newline(bytes, i + 2);
        } else if ch == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i = skip_block_comment(bytes, i + 2);
        } else if ch == b'\'' || ch == b'"' {
            i = skip_quoted(bytes, i + 1, ch);
        } else if is_ident_or_dot(ch) {
            let start = i;
            while i < bytes.len() && is_ident_or_dot(bytes[i]) {
                i += 1;
            }
            tokens.push(WordTok {
                text: sql[start..i].to_owned(),
                start,
                end: i,
            });
        } else {
            if matches!(ch, b'(' | b')' | b',') {
                tokens.push(WordTok {
                    text: (ch as char).to_string(),
                    start: i,
                    end: i + 1,
                });
            }
            i += 1;
        }
    }
    tokens
}

fn skip_to_newline(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i] != b'\n' {
        i += 1;
    }
    i
}

fn skip_block_comment(bytes: &[u8], mut i: usize) -> usize {
    while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
        i += 1;
    }
    (i + 2).min(bytes.len())
}

fn skip_quoted(bytes: &[u8], mut i: usize, quote: u8) -> usize {
    while i < bytes.len() {
        if bytes[i] == quote {
            if bytes.get(i + 1) == Some(&quote) {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    i
}

fn is_ident_or_dot(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b == b'.'
}

fn extract_aliases(tokens: &[WordTok]) -> Vec<TableAlias> {
    let mut aliases = Vec::new();
    let mut i = 0usize;
    while i + 1 < tokens.len() {
        let kw = tokens[i].text.to_ascii_uppercase();
        if !matches!(kw.as_str(), "FROM" | "JOIN" | "UPDATE" | "INTO") {
            i += 1;
            continue;
        }
        let target = &tokens[i + 1].text;
        if target == "(" || target == "," || is_clause_keyword(target) {
            i += 1;
            continue;
        }
        let (schema, table) = split_qualified(target);
        let (alias, advance) = parse_optional_alias(tokens, i + 2, &table);
        aliases.push(TableAlias { alias, schema, table });
        i += advance;
    }
    aliases
}

fn parse_optional_alias(tokens: &[WordTok], idx: usize, table: &str) -> (String, usize) {
    let Some(next) = tokens.get(idx) else {
        return (table.to_owned(), 2);
    };
    if next.text.eq_ignore_ascii_case("AS") {
        if let Some(alias_tok) = tokens.get(idx + 1) {
            if !is_delimiter_or_keyword(&alias_tok.text) {
                return (alias_tok.text.clone(), 4);
            }
        }
        return (table.to_owned(), 2);
    }
    if !is_delimiter_or_keyword(&next.text) {
        return (next.text.clone(), 3);
    }
    (table.to_owned(), 2)
}

fn split_qualified(target: &str) -> (Option<String>, String) {
    match target.split_once('.') {
        Some((s, t)) if !s.is_empty() && !t.is_empty() => (Some(s.to_owned()), t.to_owned()),
        _ => (None, target.to_owned()),
    }
}

fn extract_ctes(sql: &str, tokens: &[WordTok]) -> Vec<CteDefinition> {
    let mut ctes = Vec::new();
    let Some(with_pos) = tokens.iter().position(|t| t.text.eq_ignore_ascii_case("WITH")) else {
        return ctes;
    };
    let mut i = with_pos + 1;
    if tokens.get(i).is_some_and(|t| t.text.eq_ignore_ascii_case("RECURSIVE")) {
        i += 1;
    }
    while i < tokens.len() {
        let name = &tokens[i].text;
        if is_delimiter_or_keyword(name) {
            break;
        }
        let mut columns = Vec::new();
        let mut cursor = i + 1;
        if tokens.get(cursor).is_some_and(|t| t.text == "(") {
            cursor += 1;
            while cursor < tokens.len() && tokens[cursor].text != ")" {
                if tokens[cursor].text != "," {
                    columns.push(tokens[cursor].text.clone());
                }
                cursor += 1;
            }
            cursor += 1;
        }
        if !tokens.get(cursor).is_some_and(|t| t.text.eq_ignore_ascii_case("AS")) {
            break;
        }
        cursor += 1;
        if !tokens.get(cursor).is_some_and(|t| t.text == "(") {
            break;
        }
        let body_start = tokens[cursor].end;
        let close_idx = find_matching_paren(tokens, cursor);
        if columns.is_empty() {
            let body_end = close_idx
                .and_then(|idx| tokens.get(idx))
                .map_or(sql.len(), |tok| tok.start);
            if body_start <= body_end {
                columns = infer_select_columns(&sql[body_start..body_end]);
            }
        }
        ctes.push(CteDefinition {
            name: name.clone(),
            columns,
        });
        let Some(close_idx) = close_idx else {
            break;
        };
        cursor = close_idx + 1;
        if tokens.get(cursor).is_some_and(|t| t.text == ",") {
            i = cursor + 1;
        } else {
            break;
        }
    }
    ctes
}

fn find_matching_paren(tokens: &[WordTok], open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        if tok.text == "(" {
            depth += 1;
        } else if tok.text == ")" {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn infer_select_columns(body: &str) -> Vec<String> {
    let tokens = sql_word_tokens(body);
    let Some(sel_idx) = tokens.iter().position(|t| t.text.eq_ignore_ascii_case("SELECT")) else {
        return Vec::new();
    };
    let mut cols = Vec::new();
    let mut depth = 0usize;
    let mut current: Vec<&str> = Vec::new();
    for tok in tokens.iter().skip(sel_idx + 1) {
        if tok.text == "(" {
            depth += 1;
        } else if tok.text == ")" {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && tok.text.eq_ignore_ascii_case("FROM") {
            break;
        } else if depth == 0 && tok.text == "," {
            if let Some(name) = extract_proj_name(&current) {
                cols.push(name);
            }
            current.clear();
            continue;
        }
        if depth == 0 {
            current.push(tok.text.as_str());
        }
    }
    if let Some(name) = extract_proj_name(&current) {
        cols.push(name);
    }
    cols
}

fn extract_proj_name(expr: &[&str]) -> Option<String> {
    let last = *expr.last()?;
    if last == "*" || last == "(" || last == ")" || is_clause_keyword(last) {
        return None;
    }
    Some(last.rsplit('.').next().unwrap_or(last).to_owned())
}

fn is_delimiter_or_keyword(word: &str) -> bool {
    matches!(word, "(" | ")" | ",") || is_clause_keyword(word)
}

fn is_clause_keyword(word: &str) -> bool {
    matches!(
        word.to_ascii_uppercase().as_str(),
        "SELECT"
            | "FROM"
            | "WHERE"
            | "JOIN"
            | "LEFT"
            | "RIGHT"
            | "FULL"
            | "INNER"
            | "OUTER"
            | "CROSS"
            | "ON"
            | "USING"
            | "GROUP"
            | "HAVING"
            | "ORDER"
            | "LIMIT"
            | "OFFSET"
            | "UNION"
            | "INTERSECT"
            | "EXCEPT"
            | "SET"
            | "VALUES"
            | "RETURNING"
            | "AS"
            | "AND"
            | "OR"
    )
}
