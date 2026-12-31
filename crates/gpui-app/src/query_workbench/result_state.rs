use db_pro_core::domain::{
    connection::DriverType,
    safety::split_statements_for_driver,
    sql_syntax::{tokenize_sql, SqlSyntaxDialect, SqlTokenKind},
};
use db_pro_protocol::{UiQueryExecutionOutput, UiStatementOutput};

use super::statement_sections::{executed_statements, format_elapsed};

pub(super) const MAX_PINNED_RESULTS: usize = 5;
pub(super) const MAX_MESSAGE_LINES: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MessageTag {
    Info,
    Plan,
    Ok,
    Error,
}

#[derive(Clone)]
pub(super) struct QueryMessage {
    pub(super) timestamp_ms: u128,
    pub(super) tag: MessageTag,
    /// `§n` of the statement the message is about.
    pub(super) section: Option<usize>,
    pub(super) statement: String,
    pub(super) duration_ms: u64,
    pub(super) row_summary: Option<String>,
    pub(super) server_messages: Vec<String>,
    pub(super) error: Option<String>,
}

impl QueryMessage {
    /// A line that is not the outcome of a statement; `text` is shown as is.
    pub(super) fn note(tag: MessageTag, section: Option<usize>, text: String, timestamp_ms: u128) -> Self {
        Self {
            timestamp_ms,
            tag,
            section,
            statement: text,
            duration_ms: 0,
            row_summary: None,
            server_messages: Vec::new(),
            error: None,
        }
    }

    pub(super) fn text(&self) -> String {
        if matches!(self.tag, MessageTag::Info | MessageTag::Plan) {
            return self.statement.clone();
        }
        let section = self.section.map(|number| format!("§{number} ")).unwrap_or_default();
        let subject = format!("{section}{}", self.statement);
        match &self.error {
            Some(error) => format!("{subject} failed: {}", super::query_failure::server_message(error)),
            None => {
                let rows = self
                    .row_summary
                    .as_ref()
                    .map(|rows| format!(" · {rows}"))
                    .unwrap_or_default();
                let elapsed = format_elapsed(std::time::Duration::from_millis(self.duration_ms));
                format!("{subject} completed in {elapsed}{rows}")
            }
        }
    }
}

fn without_leading_comments(sql: &str) -> &str {
    let mut rest = sql.trim_start();
    loop {
        let after = if rest.starts_with("--") {
            rest.split_once('\n').map(|(_, after)| after)
        } else if rest.starts_with("/*") {
            rest.split_once("*/").map(|(_, after)| after)
        } else {
            None
        };
        match after {
            Some(after) => rest = after.trim_start(),
            None => return rest,
        }
    }
}

pub(super) fn statement_summary(sql: &str) -> String {
    let words = without_leading_comments(sql).split_whitespace().collect::<Vec<_>>();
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
    if label.chars().nth(28).is_some() {
        label.chars().take(27).chain(['…']).collect()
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
    let origin_statements = executed_statements(&origin.sql, driver);
    output
        .statements
        .iter()
        .map(|statement| message_for_statement(statement, &statements, &origin_statements, timestamp_ms, origin))
        .collect()
}

fn message_for_statement(
    statement: &UiStatementOutput,
    sql_statements: &[String],
    origin_statements: &[(usize, String)],
    timestamp_ms: u128,
    origin: &super::query_origin::QueryOrigin,
) -> QueryMessage {
    let sql = sql_statements
        .get(statement.statement_index)
        .map(String::as_str)
        .unwrap_or("");
    let error = statement.error.as_ref().map(|error| {
        let location = origin_statements
            .get(statement.statement_index)
            .and_then(|(offset, sql)| origin.line_column_in_statement(sql, *offset, error.position.unwrap_or(0)));
        let text = match (error.position, location) {
            (Some(_), Some((line, column))) => format!("{} (line {line}, column {column})", error.message),
            _ => error.message.clone(),
        };
        text
    });
    QueryMessage {
        timestamp_ms,
        tag: if error.is_some() {
            MessageTag::Error
        } else {
            MessageTag::Ok
        },
        section: origin
            .targets
            .get(statement.statement_index)
            .map(|section| section.number),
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

/// Only an outer source can name the result. In particular, skip FROM inside CTEs,
/// scalar subqueries, strings and comments, and don't label a derived table by its alias.
pub(super) fn result_name(sql: &str, driver: DriverType) -> Option<String> {
    let words = outer_words(sql, driver)?;
    let verb = words.iter().position(|word| {
        matches!(
            word.to_ascii_uppercase().as_str(),
            "SELECT" | "INSERT" | "UPDATE" | "DELETE"
        )
    })?;
    let source = source_index(&words, verb)?;
    let table = *words.get(source)?;
    let is_call = words.get(source + 1) == Some(&"(") && !words[verb].eq_ignore_ascii_case("insert");
    if table == "(" || is_call {
        return None;
    }
    let name = table.trim_matches(['"', '`', '[', ']']);
    if !name.starts_with(|first: char| first.is_alphabetic() || first == '_') {
        return None;
    }
    let joined = words[source + 1..].iter().any(|word| word.eq_ignore_ascii_case("join"));
    Some(if joined { format!("{name} (+)") } else { name.to_owned() })
}

/// The tokens outside every parenthesis, plus the parentheses that open and close them.
fn outer_words(sql: &str, driver: DriverType) -> Option<Vec<&str>> {
    let mut depth = 0usize;
    let mut words = Vec::new();
    for token in tokenize_sql(sql, SqlSyntaxDialect::from_driver(driver)) {
        if matches!(token.kind, SqlTokenKind::Comment | SqlTokenKind::Whitespace) {
            continue;
        }
        let word = &sql[token.range.0..token.range.1];
        if depth == 0 {
            words.push(word);
        }
        match word {
            "(" => depth += 1,
            ")" => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    Some(words)
}

/// Position of the table name the statement reads or writes, past any schema prefix.
fn source_index(words: &[&str], verb: usize) -> Option<usize> {
    let after = |keyword: &str| Some(words.iter().position(|word| word.eq_ignore_ascii_case(keyword))? + 1);
    let mut source = match words[verb].to_ascii_uppercase().as_str() {
        "UPDATE" => verb + 1,
        "INSERT" => after("into")?,
        _ => after("from")?,
    };
    while words.get(source + 1) == Some(&".") {
        source += 2;
    }
    Some(source)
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
