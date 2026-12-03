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

pub(super) fn push_qualified_columns(
    items: &mut Vec<CompletionItem>,
    seen: &mut HashSet<String>,
    schema: &UiSchemaSummary,
    qualifier: &str,
    prefix: &str,
) {
    let (schema_name, table_name) = qualifier
        .split_once('.')
        .map_or((None, qualifier), |(schema, table)| (Some(schema), table));
    for table in &schema.table_details {
        if table.name.eq_ignore_ascii_case(table_name)
            && schema_name.is_none_or(|schema| table.schema.eq_ignore_ascii_case(schema))
        {
            for column in &table.columns {
                push_column(items, seen, column, &table.name, prefix);
            }
        }
    }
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
            push_column(items, seen, column, &table.name, prefix);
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
        20,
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
