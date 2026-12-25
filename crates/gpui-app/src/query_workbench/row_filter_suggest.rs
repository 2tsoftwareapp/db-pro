//! Suggestions for the grid's WHERE and ORDER BY boxes.

use std::ops::Range;

use super::row_filter::{column_text, text_literal, ColumnKind, FilterColumn, FilterSchema};
use super::row_filter_lexer::{tokenize, Token, TokenKind};

/// Enough to choose from without hiding the grid behind the list.
const MAX_SUGGESTIONS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Suggestion {
    /// Shown in the list and written into the box.
    pub(super) text: String,
    /// What the text is: a column type, `value`, `operator` or `keyword`.
    pub(super) detail: String,
    pub(super) replace: Range<usize>,
    /// How far before the end of `text` the caret goes, to land inside quotes.
    pub(super) caret_back: usize,
}

/// What may come next at the caret.
enum Expected<'a> {
    Column,
    Operator(&'a FilterColumn),
    Value(&'a FilterColumn),
    Join,
}

pub(super) fn suggest_where(schema: &FilterSchema, text: &str, caret: usize) -> Vec<Suggestion> {
    let Some((before, partial)) = split_at_caret(text, caret) else {
        return Vec::new();
    };
    let typed = partial.typed.to_lowercase();
    let mut found: Vec<(String, String, usize)> = Vec::new();
    match expected_next(schema, &before) {
        Expected::Column => {
            let columns = matching_columns(schema, &typed);
            // A short list has room for the usual comparisons of each column.
            let comparisons = match columns.len() {
                1 => usize::MAX,
                2..=4 => 2,
                _ => 0,
            };
            for column in columns {
                let name = column_text(&column.name);
                found.push((name.clone(), column.data_type.clone(), 0));
                found.extend(
                    predicates(schema, column)
                        .into_iter()
                        .take(comparisons)
                        .map(|(text, back)| (format!("{name} {text}"), column.data_type.clone(), back)),
                );
            }
        }
        Expected::Operator(column) => found.extend(
            predicates(schema, column)
                .into_iter()
                .filter(|(text, _)| text.to_lowercase().starts_with(&typed))
                .map(|(text, back)| (text, "operator".to_owned(), back)),
        ),
        Expected::Value(column) => found.extend(
            values(column)
                .into_iter()
                .filter(|value| value.trim_matches('\'').to_lowercase().starts_with(&typed))
                .map(|value| (value, "value".to_owned(), 0)),
        ),
        Expected::Join => found.extend(
            ["AND", "OR"]
                .into_iter()
                .filter(|word| word.to_lowercase().starts_with(&typed))
                .map(|word| (word.to_owned(), "keyword".to_owned(), 0)),
        ),
    }
    finish(text, partial, found)
}

pub(super) fn suggest_order(schema: &FilterSchema, text: &str, caret: usize) -> Vec<Suggestion> {
    let Some((before, partial)) = split_at_caret(text, caret) else {
        return Vec::new();
    };
    let typed = partial.typed.to_lowercase();
    let expects_column = before.last().is_none_or(|token| token.is_symbol(","));
    let found = if expects_column {
        let used: Vec<&FilterColumn> = before.iter().filter_map(|token| column_of(schema, token)).collect();
        matching_columns(schema, &typed)
            .into_iter()
            .filter(|column| !used.contains(column))
            .map(|column| (column_text(&column.name), column.data_type.clone(), 0))
            .collect()
    } else if before.last().is_some_and(|token| column_of(schema, token).is_some()) {
        ["ASC", "DESC"]
            .into_iter()
            .filter(|word| word.to_lowercase().starts_with(&typed))
            .map(|word| (word.to_owned(), "direction".to_owned(), 0))
            .collect()
    } else {
        Vec::new()
    };
    finish(text, partial, found)
}

struct Partial {
    typed: String,
    range: Range<usize>,
}

/// Splits the text into the finished tokens before the caret and the one being typed.
fn split_at_caret(text: &str, caret: usize) -> Option<(Vec<Token>, Partial)> {
    let mut tokens = tokenize(text.get(..caret)?);
    let typed = match tokens.last() {
        Some(Token {
            kind: TokenKind::Word(word),
            range,
        }) if range.end == caret => Some(word.clone()),
        Some(Token {
            kind: TokenKind::Unclosed { text, .. },
            ..
        }) => Some(text.clone()),
        _ => None,
    };
    let Some(typed) = typed else {
        return Some((
            tokens,
            Partial {
                typed: String::new(),
                range: caret..caret,
            },
        ));
    };
    let start = tokens.pop()?.range.start;
    // Editing inside a word replaces the whole word, not just its first half.
    let rest = tokenize(text)
        .into_iter()
        .find(|token| token.range.start == start && matches!(token.kind, TokenKind::Word(_)));
    let end = rest.map_or(caret, |token| token.range.end.max(caret));
    Some((
        tokens,
        Partial {
            typed,
            range: start..end,
        },
    ))
}

fn expected_next<'a>(schema: &'a FilterSchema, tokens: &[Token]) -> Expected<'a> {
    let mut column: Option<&FilterColumn> = None;
    let mut expected = Expected::Column;
    let mut between = false;
    for token in tokens {
        expected = match (&token.kind, column) {
            (TokenKind::Word(word), current) => match (word.to_ascii_lowercase().as_str(), current) {
                ("and", Some(current)) if between => {
                    between = false;
                    Expected::Value(current)
                }
                ("and" | "or", _) => {
                    column = None;
                    Expected::Column
                }
                ("not", None) => Expected::Column,
                ("not", Some(current)) => Expected::Operator(current),
                ("is", _) => Expected::Join,
                ("between", Some(current)) => {
                    between = true;
                    Expected::Value(current)
                }
                ("in" | "like" | "ilike", Some(current)) => Expected::Value(current),
                ("true" | "false" | "null", _) => Expected::Join,
                (_, None) => next_after_column(schema, token, &mut column),
                _ => Expected::Join,
            },
            (TokenKind::Quoted(_), None) => next_after_column(schema, token, &mut column),
            (TokenKind::Symbol("("), None) => Expected::Column,
            (TokenKind::Symbol(")"), _) => Expected::Join,
            (TokenKind::Symbol(_), Some(current)) => Expected::Value(current),
            _ => Expected::Join,
        };
    }
    expected
}

fn next_after_column<'a>(
    schema: &'a FilterSchema,
    token: &Token,
    column: &mut Option<&'a FilterColumn>,
) -> Expected<'a> {
    *column = column_of(schema, token);
    column.map_or(Expected::Join, Expected::Operator)
}

fn column_of<'a>(schema: &'a FilterSchema, token: &Token) -> Option<&'a FilterColumn> {
    match &token.kind {
        TokenKind::Word(name) => schema.column(name, false),
        TokenKind::Quoted(name) => schema.column(name, true),
        _ => None,
    }
}

/// Columns starting with the typed text, then columns containing it.
fn matching_columns<'a>(schema: &'a FilterSchema, typed: &str) -> Vec<&'a FilterColumn> {
    let (mut starts, mut contains) = (Vec::new(), Vec::new());
    for column in &schema.columns {
        let name = column.name.to_lowercase();
        if name == typed {
            return vec![column];
        }
        if name.starts_with(typed) {
            starts.push(column);
        } else if name.contains(typed) {
            contains.push(column);
        }
    }
    starts.extend(contains);
    starts
}

/// Comparisons that make sense for the column, each with the caret offset from its end.
fn predicates(schema: &FilterSchema, column: &FilterColumn) -> Vec<(String, usize)> {
    let mut found: Vec<(String, usize)> = Vec::new();
    match column.kind() {
        ColumnKind::Enum => {
            found.extend(
                values(column)
                    .into_iter()
                    .take(5)
                    .map(|value| (format!("= {value}"), 0)),
            );
            found.push((format!("IN ({})", values(column).join(", ")), 0));
        }
        ColumnKind::Boolean => found.extend(values(column).into_iter().map(|value| (format!("= {value}"), 0))),
        ColumnKind::Number => {
            found.extend(["= ", "> ", ">= ", "< ", "<= "].map(|operator| (operator.to_owned(), 0)));
            found.push(("BETWEEN ".to_owned(), 0));
            found.push(("IN ()".to_owned(), 1));
        }
        ColumnKind::Temporal => {
            found.extend([">= ''", "< ''", "= ''"].map(|operator| (operator.to_owned(), 1)));
            if schema.is_postgres() {
                found.push((">= 'today'".to_owned(), 0));
            }
        }
        ColumnKind::Text | ColumnKind::Other => {
            found.push(("= ''".to_owned(), 1));
            found.push(("LIKE '%%'".to_owned(), 2));
            if schema.is_postgres() {
                found.push(("ILIKE '%%'".to_owned(), 2));
            }
            found.push(("IN ('')".to_owned(), 2));
        }
        ColumnKind::Json => found.push(("LIKE '%%'".to_owned(), 2)),
        ColumnKind::Binary => {}
    }
    found.push(("IS NULL".to_owned(), 0));
    found.push(("IS NOT NULL".to_owned(), 0));
    found
}

fn values(column: &FilterColumn) -> Vec<String> {
    match column.kind() {
        ColumnKind::Enum => column.enum_labels.iter().map(|label| text_literal(label)).collect(),
        ColumnKind::Boolean => vec!["true".to_owned(), "false".to_owned()],
        _ => Vec::new(),
    }
}

/// Drops a suggestion that would leave the text as it is.
fn finish(text: &str, partial: Partial, found: Vec<(String, String, usize)>) -> Vec<Suggestion> {
    let current = text.get(partial.range.clone()).unwrap_or_default();
    found
        .into_iter()
        .filter(|(text, detail, _)| {
            let keyword = matches!(detail.as_str(), "operator" | "keyword" | "direction");
            text != current && !(keyword && text.eq_ignore_ascii_case(current))
        })
        .take(MAX_SUGGESTIONS)
        .map(|(text, detail, caret_back)| Suggestion {
            text,
            detail,
            replace: partial.range.clone(),
            caret_back,
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/row_filter_suggest_tests.rs"]
mod tests;
