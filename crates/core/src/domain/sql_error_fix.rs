//! Turns a reported statement error into a single text replacement, when the
//! error names exactly one identifier that can be corrected with confidence.

use std::ops::Range;

use super::connection::DriverType;
use super::sql_dialect::quote_sql_identifier;
use super::sql_syntax::{tokenize_sql, SqlSyntaxDialect, SqlSyntaxToken, SqlTokenKind};

/// Where the replacement text came from. The UI must not present a DB Pro guess
/// as something the server said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlFixSource {
    /// The server's own HINT names the replacement.
    ServerHint,
    /// The closest name in the loaded schema.
    SimilarName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlErrorFix {
    /// Byte range inside the failed statement.
    pub range: Range<usize>,
    pub replacement: String,
    pub source: SqlFixSource,
}

#[derive(Debug, Clone, Copy)]
pub struct SqlErrorReport<'a> {
    pub statement: &'a str,
    pub driver: DriverType,
    /// One-based character position inside `statement`.
    pub position: Option<usize>,
    pub message: &'a str,
    pub hint: Option<&'a str>,
}

/// Names the loaded schema knows, already narrowed to the failed statement.
#[derive(Debug, Clone, Default)]
pub struct KnownSqlNames {
    pub tables: Vec<String>,
    pub columns: Vec<String>,
}

/// The one replacement that repairs the statement, or `None` when the error is
/// ambiguous or does not name an identifier.
pub fn suggest_error_fix(report: &SqlErrorReport<'_>, known: &KnownSqlNames) -> Option<SqlErrorFix> {
    let words = SqlNames::parse(report.statement, report.driver);
    if let Some(hint) = report.hint {
        return fix_from_hint(report, &words, hint);
    }
    let (missing, kind) = missing_name(report.message)?;
    let candidates = match kind {
        MissingName::Column => &known.columns,
        MissingName::Table => &known.tables,
    };
    let target = words.last_part_named(report, missing)?;
    Some(SqlErrorFix {
        range: target,
        replacement: quote_if_needed(report.driver, closest_name(missing, candidates)?),
        source: SqlFixSource::SimilarName,
    })
}

const HINT_COLUMN: &str = "Perhaps you meant to reference the column ";
const HINT_ALIAS: &str = "Perhaps you meant to reference the table alias ";

/// PostgreSQL quotes the whole `table.column` path as one name, and lists two
/// columns when it cannot choose. Both a second column and a dotted name make
/// the text ambiguous, so neither yields a fix.
fn fix_from_hint(report: &SqlErrorReport<'_>, words: &SqlNames<'_>, hint: &str) -> Option<SqlErrorFix> {
    let named = words.at_position(report)?;
    if let Some(rest) = hint.strip_prefix(HINT_COLUMN) {
        let (table, column) = sole_quoted_name(rest)?.split_once('.')?;
        if column.contains('.') {
            return None;
        }
        return Some(SqlErrorFix {
            range: named.first()?.start..named.last()?.end,
            replacement: format!(
                "{}.{}",
                quote_if_needed(report.driver, table),
                quote_if_needed(report.driver, column)
            ),
            source: SqlFixSource::ServerHint,
        });
    }
    let alias = sole_quoted_name(hint.strip_prefix(HINT_ALIAS)?)?;
    (named.len() > 1).then(|| SqlErrorFix {
        range: named[0].start..named[named.len() - 2].end,
        replacement: quote_if_needed(report.driver, alias),
        source: SqlFixSource::ServerHint,
    })
}

/// The name in `"name".`, only when nothing else follows it.
fn sole_quoted_name(text: &str) -> Option<&str> {
    let name = text.trim().strip_suffix('.')?.strip_prefix('"')?.strip_suffix('"')?;
    (!name.is_empty() && !name.contains('"')).then_some(name)
}

#[derive(Clone, Copy)]
enum MissingName {
    Column,
    Table,
}

/// The unqualified name an "unknown column/table" message is about.
fn missing_name(message: &str) -> Option<(&str, MissingName)> {
    let line = message.lines().next()?;
    let postgres = |prefix: &str| {
        let start = line.find(prefix)? + prefix.len();
        let name = line[start..].strip_suffix(" does not exist")?;
        Some(name.trim_matches('"'))
    };
    let sqlite = |prefix: &str| line.find(prefix).map(|start| line[start + prefix.len()..].trim());
    let (path, kind) = postgres("column ")
        .or_else(|| sqlite("no such column: "))
        .map(|name| (name, MissingName::Column))
        .or_else(|| {
            postgres("relation ")
                .or_else(|| sqlite("no such table: "))
                .map(|name| (name, MissingName::Table))
        })?;
    let name = path.rsplit('.').next()?.trim_matches('"');
    (!name.is_empty() && !name.contains(' ')).then_some((name, kind))
}

/// The nearest candidate, when one is clearly nearest.
fn closest_name<'a>(name: &str, candidates: &'a [String]) -> Option<&'a str> {
    let wanted = name.to_lowercase();
    let limit = (wanted.chars().count() / 3).clamp(1, 3);
    let mut best: Option<(usize, &str)> = None;
    let mut tied = false;
    for candidate in candidates {
        let distance = edit_distance(&wanted, &candidate.to_lowercase());
        if distance > limit || candidate == name {
            continue;
        }
        match best {
            Some((nearest, _)) if distance > nearest => {}
            Some((nearest, known)) if distance == nearest => tied |= known != candidate,
            _ => {
                best = Some((distance, candidate));
                tied = false;
            }
        }
    }
    best.filter(|_| !tied).map(|(_, candidate)| candidate)
}

/// Edits between two names, counting two swapped neighbours as one edit.
fn edit_distance(left: &str, right: &str) -> usize {
    let left = left.chars().collect::<Vec<_>>();
    let right = right.chars().collect::<Vec<_>>();
    let mut rows = vec![vec![0; right.len() + 1]; left.len() + 1];
    for (index, row) in rows.iter_mut().enumerate() {
        row[0] = index;
    }
    rows[0] = (0..=right.len()).collect();
    for i in 1..=left.len() {
        for j in 1..=right.len() {
            let changed = usize::from(left[i - 1] != right[j - 1]);
            let mut cost = (rows[i - 1][j] + 1)
                .min(rows[i][j - 1] + 1)
                .min(rows[i - 1][j - 1] + changed);
            if i > 1 && j > 1 && left[i - 1] == right[j - 2] && left[i - 2] == right[j - 1] {
                cost = cost.min(rows[i - 2][j - 2] + 1);
            }
            rows[i][j] = cost;
        }
    }
    rows[left.len()][right.len()]
}

/// Quote a name only when writing it bare would change its meaning.
fn quote_if_needed(driver: DriverType, name: &str) -> String {
    let dialect = SqlSyntaxDialect::from_driver(driver);
    let folds_case = !matches!(driver, DriverType::SQLite | DriverType::Mysql | DriverType::SqlServer);
    let bare_characters = name.chars().all(|ch| {
        ch == '_' || ch.is_ascii_digit() || ch.is_ascii_lowercase() || (!folds_case && ch.is_ascii_uppercase())
    });
    let bare_token = matches!(
        tokenize_sql(name, dialect).as_slice(),
        [token] if token.kind == SqlTokenKind::Identifier
    );
    if bare_characters && bare_token {
        name.to_owned()
    } else {
        quote_sql_identifier(driver, name)
    }
}

/// Dotted names of a statement; strings and comments are not names.
struct SqlNames<'a> {
    statement: &'a str,
    paths: Vec<Vec<Range<usize>>>,
}

impl<'a> SqlNames<'a> {
    fn parse(statement: &'a str, driver: DriverType) -> Self {
        let mut paths: Vec<Vec<Range<usize>>> = Vec::new();
        let mut after_dot = false;
        for SqlSyntaxToken {
            range: (start, end),
            kind,
        } in tokenize_sql(statement, SqlSyntaxDialect::from_driver(driver))
        {
            match kind {
                SqlTokenKind::Identifier | SqlTokenKind::Keyword | SqlTokenKind::Function | SqlTokenKind::Type => {
                    match paths.last_mut() {
                        Some(path) if after_dot => path.push(start..end),
                        _ => paths.push(std::iter::once(start..end).collect()),
                    }
                    after_dot = false;
                }
                _ => {
                    after_dot = &statement[start..end] == "."
                        && paths
                            .last()
                            .and_then(|path| path.last())
                            .is_some_and(|last| last.end == start);
                }
            }
        }
        Self { statement, paths }
    }

    fn at_position(&self, report: &SqlErrorReport<'_>) -> Option<&[Range<usize>]> {
        let index = report.position?.checked_sub(1)?;
        let (byte, _) = self.statement.char_indices().nth(index)?;
        self.paths
            .iter()
            .find(|path| path.iter().any(|part| part.contains(&byte)))
            .map(Vec::as_slice)
    }

    /// The path part spelled `name`: the one the error points at, or the only one.
    fn last_part_named(&self, report: &SqlErrorReport<'_>, name: &str) -> Option<Range<usize>> {
        let is_named = |part: &Range<usize>| {
            self.statement[part.clone()]
                .trim_matches(['"', '`', '[', ']'])
                .eq_ignore_ascii_case(name)
        };
        if let Some(path) = self.at_position(report) {
            return path.last().filter(|part| is_named(part)).cloned();
        }
        let mut matching = self
            .paths
            .iter()
            .filter_map(|path| path.last())
            .filter(|part| is_named(part));
        let only = matching.next()?;
        matching.next().is_none().then(|| only.clone())
    }
}

#[cfg(test)]
#[path = "tests/sql_error_fix_tests.rs"]
mod tests;
