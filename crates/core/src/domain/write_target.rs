//! Which row one `INSERT`, `UPDATE` or `DELETE` was meant to change.
//!
//! Read from the statement text after a lost connection, to fetch that row again
//! with a plain `SELECT`. Anything that is not a literal stays unknown: a wrong
//! guess would show the user the wrong row.

use crate::domain::connection::DriverType;
use crate::domain::sql_syntax::{tokenize_sql, SqlSyntaxDialect, SqlTokenKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteVerb {
    Insert,
    Update,
    Delete,
}

impl WriteVerb {
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Insert => "INSERT",
            Self::Update => "UPDATE",
            Self::Delete => "DELETE",
        }
    }
}

/// What a statement assigns to a column or compares it with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteValue {
    Null,
    /// A literal, without its quotes.
    Literal(String),
    /// Computed by the server; the text is kept to show it.
    Expression(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteTarget {
    pub verb: WriteVerb,
    pub schema: Option<String>,
    pub table: String,
    /// Columns in statement order. For `INSERT`, the inserted row.
    pub assignments: Vec<(String, WriteValue)>,
    /// `column = literal` parts of `WHERE`, when it holds nothing else.
    conditions: Option<Vec<(String, String)>>,
    /// The statement resolves conflicts itself, so its values may not be the row's.
    pub may_keep_existing_row: bool,
}

impl WriteTarget {
    /// The literal primary key of the one row this statement names.
    pub fn row_key(&self, primary_key: &[String]) -> Option<Vec<(String, String)>> {
        if primary_key.is_empty() {
            return None;
        }
        let assigned = |column: &str| {
            self.assignments
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(column))
                .map(|(_, value)| value)
        };
        primary_key
            .iter()
            .map(|column| {
                let value = match (self.verb, assigned(column)) {
                    (WriteVerb::Insert, Some(WriteValue::Literal(value))) => value.clone(),
                    (WriteVerb::Update | WriteVerb::Delete, None) => self
                        .conditions
                        .as_ref()?
                        .iter()
                        .find(|(name, _)| name.eq_ignore_ascii_case(column))
                        .map(|(_, value)| value.clone())?,
                    _ => return None,
                };
                Some((column.clone(), value))
            })
            .collect()
    }
}

/// The target of a single statement, or `None` when it is not a plain row write.
pub fn parse_write_target(sql: &str, driver: DriverType) -> Option<WriteTarget> {
    let mut parser = Parser::new(sql, driver);
    let verb = match parser.word()?.as_str() {
        "INSERT" => WriteVerb::Insert,
        "UPDATE" => WriteVerb::Update,
        "DELETE" => WriteVerb::Delete,
        _ => return None,
    };
    parser.advance();
    match verb {
        WriteVerb::Insert => parser.insert(),
        WriteVerb::Update => parser.update(),
        WriteVerb::Delete => parser.delete(),
    }
}

struct Token<'a> {
    text: &'a str,
    start: usize,
    end: usize,
    kind: SqlTokenKind,
}

struct Parser<'a> {
    sql: &'a str,
    driver: DriverType,
    tokens: Vec<Token<'a>>,
    index: usize,
}

impl<'a> Parser<'a> {
    fn new(sql: &'a str, driver: DriverType) -> Self {
        let tokens = tokenize_sql(sql, SqlSyntaxDialect::from_driver(driver))
            .into_iter()
            .filter(|token| !matches!(token.kind, SqlTokenKind::Whitespace | SqlTokenKind::Comment))
            .map(|token| Token {
                text: &sql[token.range.0..token.range.1],
                start: token.range.0,
                end: token.range.1,
                kind: token.kind,
            })
            .collect();
        Self {
            sql,
            driver,
            tokens,
            index: 0,
        }
    }

    fn peek(&self) -> Option<&Token<'a>> {
        self.tokens.get(self.index)
    }

    fn advance(&mut self) {
        self.index += 1;
    }

    /// The next token as an upper-case word; quoted names are never keywords.
    fn word(&self) -> Option<String> {
        self.peek()
            .filter(|token| token.text.starts_with(|c: char| c.is_alphabetic() || c == '_'))
            .map(|token| token.text.to_ascii_uppercase())
    }

    fn take_word(&mut self, word: &str) -> bool {
        let found = self.word().is_some_and(|next| next == word);
        self.index += usize::from(found);
        found
    }

    fn take_symbol(&mut self, symbol: &str) -> bool {
        let found = self.peek().is_some_and(|token| token.text == symbol);
        self.index += usize::from(found);
        found
    }

    fn at_end(&self) -> bool {
        self.peek().is_none_or(|token| token.text == ";")
    }

    fn name(&mut self) -> Option<String> {
        let token = self.peek()?;
        let name = unquote_name(token.text, self.driver)?;
        self.advance();
        Some(name)
    }

    /// `[schema.]table`; a third part would name another database.
    fn table(&mut self) -> Option<(Option<String>, String)> {
        let first = self.name()?;
        if !self.take_symbol(".") {
            return Some((None, first));
        }
        let table = self.name()?;
        (!self.take_symbol(".")).then_some((Some(first), table))
    }

    /// A column, with any table qualifier dropped.
    fn column(&mut self) -> Option<String> {
        let mut column = self.name()?;
        while self.take_symbol(".") {
            column = self.name()?;
        }
        Some(column)
    }

    fn insert(mut self) -> Option<WriteTarget> {
        let replaces = self.take_word("OR");
        if replaces {
            self.advance();
        }
        if !self.take_word("INTO") {
            return None;
        }
        let (schema, table) = self.table()?;
        let mut target = WriteTarget {
            verb: WriteVerb::Insert,
            schema,
            table,
            assignments: Vec::new(),
            conditions: None,
            may_keep_existing_row: replaces,
        };
        if let Some(assignments) = self.inserted_row() {
            target.assignments = assignments;
            target.may_keep_existing_row |= !(self.at_end() || self.take_word("RETURNING"));
        }
        Some(target)
    }

    /// `(columns) VALUES (values)` for exactly one row.
    fn inserted_row(&mut self) -> Option<Vec<(String, WriteValue)>> {
        let mut columns = Vec::new();
        if !self.take_symbol("(") {
            return None;
        }
        loop {
            columns.push(self.name()?);
            if self.take_symbol(")") {
                break;
            }
            if !self.take_symbol(",") {
                return None;
            }
        }
        if !self.take_word("VALUES") || !self.take_symbol("(") {
            return None;
        }
        let mut values = Vec::new();
        loop {
            values.push(self.value(&[])?);
            if self.take_symbol(")") {
                break;
            }
            if !self.take_symbol(",") {
                return None;
            }
        }
        let is_single_row = !self.take_symbol(",");
        (is_single_row && columns.len() == values.len()).then(|| columns.into_iter().zip(values).collect())
    }

    fn update(mut self) -> Option<WriteTarget> {
        self.take_word("ONLY");
        let (schema, table) = self.table()?;
        self.skip_alias("SET");
        if !self.take_word("SET") {
            return None;
        }
        let assignments = self.assignments();
        let conditions = assignments.is_some().then(|| self.conditions()).flatten();
        Some(WriteTarget {
            verb: WriteVerb::Update,
            schema,
            table,
            assignments: assignments.unwrap_or_default(),
            conditions,
            may_keep_existing_row: false,
        })
    }

    fn delete(mut self) -> Option<WriteTarget> {
        if !self.take_word("FROM") {
            return None;
        }
        self.take_word("ONLY");
        let (schema, table) = self.table()?;
        self.skip_alias("WHERE");
        let conditions = self.conditions();
        Some(WriteTarget {
            verb: WriteVerb::Delete,
            schema,
            table,
            assignments: Vec::new(),
            conditions,
            may_keep_existing_row: false,
        })
    }

    fn skip_alias(&mut self, next_clause: &str) {
        if self.take_word("AS") || (!self.at_end() && self.word().as_deref() != Some(next_clause)) {
            self.advance();
        }
    }

    fn assignments(&mut self) -> Option<Vec<(String, WriteValue)>> {
        let mut assignments = Vec::new();
        loop {
            let column = self.column()?;
            if !self.take_symbol("=") {
                return None;
            }
            assignments.push((column, self.value(&["WHERE", "FROM", "RETURNING", "ORDER", "LIMIT"])?));
            if !self.take_symbol(",") {
                return Some(assignments);
            }
        }
    }

    /// A value up to the next top-level comma, closing parenthesis or clause.
    fn value(&mut self, clauses: &[&str]) -> Option<WriteValue> {
        let first = self.index;
        let mut depth = 0_usize;
        while let Some(token) = self.peek() {
            let ends = depth == 0
                && (matches!(token.text, "," | ")" | ";")
                    || self.word().is_some_and(|word| clauses.contains(&word.as_str())));
            if ends {
                break;
            }
            match token.text {
                "(" | "[" => depth += 1,
                ")" | "]" => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.advance();
        }
        let tokens = &self.tokens[first..self.index];
        let (start, end) = (tokens.first()?.start, tokens.last()?.end);
        Some(literal(tokens).unwrap_or_else(|| WriteValue::Expression(self.sql[start..end].to_owned())))
    }

    /// `WHERE a = 1 AND b = 'x'` and nothing after it that narrows the rows.
    fn conditions(&mut self) -> Option<Vec<(String, String)>> {
        if !self.take_word("WHERE") {
            return None;
        }
        let mut conditions = Vec::new();
        loop {
            let column = self.column()?;
            if !self.take_symbol("=") {
                return None;
            }
            let WriteValue::Literal(value) = self.value(&["AND", "OR", "RETURNING", "ORDER", "LIMIT", "WITH"])? else {
                return None;
            };
            conditions.push((column, value));
            if !self.take_word("AND") {
                break;
            }
        }
        (self.at_end() || self.take_word("RETURNING")).then_some(conditions)
    }
}

fn literal(tokens: &[Token<'_>]) -> Option<WriteValue> {
    let (sign, token) = match tokens {
        [token] => ("", token),
        [sign, token] if sign.text == "-" && token.kind == SqlTokenKind::Number => ("-", token),
        _ => return None,
    };
    match token.kind {
        SqlTokenKind::Number => Some(WriteValue::Literal(format!("{sign}{}", token.text))),
        // A backslash may be an escape, depending on server settings.
        SqlTokenKind::String if !token.text.contains('\\') => {
            let inner = token.text.strip_prefix('\'')?.strip_suffix('\'')?;
            Some(WriteValue::Literal(inner.replace("''", "'")))
        }
        _ => match token.text.to_ascii_uppercase().as_str() {
            "NULL" => Some(WriteValue::Null),
            "TRUE" | "FALSE" => Some(WriteValue::Literal(token.text.to_ascii_lowercase())),
            _ => None,
        },
    }
}

/// The stored spelling of a name: PostgreSQL folds unquoted names to lower case.
fn unquote_name(text: &str, driver: DriverType) -> Option<String> {
    for (open, close) in [('"', '"'), ('`', '`'), ('[', ']')] {
        if let Some(inner) = text.strip_prefix(open) {
            let inner = inner.strip_suffix(close)?;
            return Some(inner.replace(&format!("{close}{close}"), &close.to_string()));
        }
    }
    if !text.starts_with(|c: char| c.is_alphabetic() || c == '_') {
        return None;
    }
    Some(match driver {
        DriverType::Postgres => text.to_ascii_lowercase(),
        _ => text.to_owned(),
    })
}

#[cfg(test)]
#[path = "tests/write_target_tests.rs"]
mod tests;
