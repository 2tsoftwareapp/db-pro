use db_pro_core::domain::{connection::DriverType, safety::split_statements_for_driver};
use db_pro_protocol::{UiQueryExecutionOutput, UiStatementOutput};

pub(super) const MAX_PINNED_RESULTS: usize = 5;
pub(super) const MAX_MESSAGE_LINES: usize = 500;

#[derive(Clone)]
pub(super) struct QueryMessage {
    pub(super) timestamp_ms: u128,
    pub(super) statement: String,
    pub(super) duration_ms: u64,
    pub(super) row_summary: Option<String>,
    pub(super) server_messages: Vec<String>,
    pub(super) error: Option<String>,
}

pub(super) fn statement_summary(sql: &str) -> String {
    let words = sql.split_whitespace().collect::<Vec<_>>();
    let verb = words
        .first()
        .copied()
        .unwrap_or("Statement")
        .trim_matches(|c: char| !c.is_ascii_alphabetic());
    let table = words
        .windows(2)
        .find(|pair| {
            matches!(
                pair[0]
                    .trim_matches(|c: char| !c.is_ascii_alphabetic())
                    .to_ascii_uppercase()
                    .as_str(),
                "FROM" | "INTO" | "UPDATE" | "JOIN" | "TABLE"
            )
        })
        .map(|pair| pair[1].trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.'));
    let label = match table.filter(|name| !name.is_empty()) {
        Some(table) => format!("{} {table}", verb.to_ascii_uppercase()),
        None => verb.to_ascii_uppercase(),
    };
    let mut end = label.len().min(28);
    while !label.is_char_boundary(end) {
        end -= 1;
    }
    if end < label.len() {
        format!("{}…", &label[..end.saturating_sub(1)])
    } else {
        label
    }
}

pub(super) fn build_messages(
    sql: &str,
    driver: DriverType,
    output: &UiQueryExecutionOutput,
    timestamp_ms: u128,
    origin: &super::query_origin::QueryOrigin,
) -> Vec<QueryMessage> {
    let statements = split_statements_for_driver(sql, driver);
    let origin_statements = split_statements_for_driver(&origin.sql, driver);
    let offsets = statement_offsets(&origin.sql, &origin_statements);
    output
        .statements
        .iter()
        .map(|statement| {
            message_for_statement(
                statement,
                &statements,
                &origin_statements,
                &offsets,
                timestamp_ms,
                origin,
            )
        })
        .collect()
}

fn statement_offsets(sql: &str, statements: &[String]) -> Vec<usize> {
    let mut search_from = 0;
    statements
        .iter()
        .map(|statement| {
            let offset = sql
                .get(search_from..)
                .and_then(|tail| tail.find(statement))
                .map_or(search_from, |relative| search_from + relative);
            search_from = offset.saturating_add(statement.len());
            offset
        })
        .collect()
}

fn message_for_statement(
    statement: &UiStatementOutput,
    sql_statements: &[String],
    origin_statements: &[String],
    offsets: &[usize],
    timestamp_ms: u128,
    origin: &super::query_origin::QueryOrigin,
) -> QueryMessage {
    let sql = sql_statements
        .get(statement.statement_index)
        .map(String::as_str)
        .unwrap_or("");
    let error = statement.error.as_ref().map(|error| {
        let index = statement.statement_index;
        let location = origin_statements
            .get(index)
            .zip(offsets.get(index))
            .and_then(|(sql, offset)| origin.line_column_in_statement(sql, *offset, error.position.unwrap_or(0)));
        let text = match (error.position, location) {
            (Some(_), Some((line, column))) => format!("{} (line {line}, column {column})", error.message),
            _ => error.message.clone(),
        };
        text
    });
    QueryMessage {
        timestamp_ms,
        statement: statement_summary(sql),
        duration_ms: statement.duration_ms,
        row_summary: statement
            .result_set
            .as_ref()
            .map(|result| format!("{} rows", result.row_count))
            .or_else(|| statement.affected_rows.map(|rows| format!("{} affected", rows))),
        server_messages: statement.message.iter().cloned().collect(),
        error,
    }
}

pub(super) fn result_tab_label(sql: &str, statement: &UiStatementOutput) -> String {
    let summary = statement_summary(sql);
    let metric = statement
        .result_set
        .as_ref()
        .map(|result| format!("{} rows", result.row_count))
        .or_else(|| statement.affected_rows.map(|rows| format!("{rows} affected")))
        .or_else(|| statement.error.as_ref().map(|_| "error".to_owned()))
        .unwrap_or_else(|| "done".to_owned());
    format!("{summary} · {metric} · {} ms", statement.duration_ms)
}

pub(super) fn pin_result<T>(items: &mut Vec<T>, item: T) -> Result<(), T> {
    if items.len() >= MAX_PINNED_RESULTS {
        return Err(item);
    }
    items.push(item);
    Ok(())
}

pub(super) fn remove_pinned<T>(items: &mut Vec<T>, index: usize) -> Option<T> {
    (index < items.len()).then(|| items.remove(index))
}

#[cfg(test)]
#[path = "tests/result_state_tests.rs"]
mod tests;
