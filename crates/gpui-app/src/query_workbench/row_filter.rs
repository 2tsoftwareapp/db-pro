//! Parser for the grid's WHERE and ORDER BY boxes.
//!
//! The boxes accept a fixed subset of SQL. The text itself is never sent to the
//! server: it becomes a `UiRowCondition`, whose columns are checked against the
//! table and whose values are bound as parameters.

use std::ops::Range;

use db_pro_core::domain::connection::DriverType;
use db_pro_protocol::{UiCompareOperator, UiConditionColumn, UiRowCondition, UiTableDataSort};

use super::row_filter_lexer::{tokenize, Token, TokenKind};

const MAX_DEPTH: usize = 32;
const MAX_LIST_VALUES: usize = 500;

/// Words that start or join predicates; a column with such a name needs quotes.
const KEYWORDS: [&str; 15] = [
    "and", "or", "not", "in", "is", "null", "like", "ilike", "between", "true", "false", "asc", "desc", "order",
    "where",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ColumnKind {
    Number,
    Boolean,
    Temporal,
    Text,
    Enum,
    Json,
    Binary,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FilterColumn {
    pub(super) name: String,
    pub(super) data_type: String,
    pub(super) enum_labels: Vec<String>,
}

impl FilterColumn {
    pub(super) fn kind(&self) -> ColumnKind {
        if !self.enum_labels.is_empty() {
            return ColumnKind::Enum;
        }
        let data_type = self.data_type.trim().to_ascii_lowercase();
        let base = data_type.split(['(', ' ']).next().unwrap_or_default();
        if data_type.ends_with("[]") {
            return ColumnKind::Other;
        }
        match base {
            "bool" | "boolean" => ColumnKind::Boolean,
            // SQL Server's bit; PostgreSQL's bit strings always carry a length.
            "bit" if data_type == "bit" => ColumnKind::Boolean,
            "date" | "datetime" | "datetime2" | "smalldatetime" | "datetimeoffset" | "timestamp" | "timestamptz"
            | "time" | "timetz" => ColumnKind::Temporal,
            "json" | "jsonb" => ColumnKind::Json,
            "bytea" | "blob" | "tinyblob" | "mediumblob" | "longblob" | "binary" | "varbinary" | "raw" | "image" => {
                ColumnKind::Binary
            }
            "text" | "varchar" | "varchar2" | "nvarchar" | "nvarchar2" | "char" | "nchar" | "character" | "bpchar"
            | "citext" | "clob" | "nclob" | "tinytext" | "mediumtext" | "longtext" | "name" | "string" => {
                ColumnKind::Text
            }
            "int" | "integer" | "int2" | "int4" | "int8" | "tinyint" | "smallint" | "mediumint" | "bigint"
            | "serial" | "bigserial" | "smallserial" | "numeric" | "decimal" | "number" | "real" | "float"
            | "float4" | "float8" | "double" => ColumnKind::Number,
            _ => ColumnKind::Other,
        }
    }

    fn is_fractional(&self) -> bool {
        let data_type = self.data_type.trim().to_ascii_lowercase();
        ["numeric", "decimal", "real", "float", "double"]
            .iter()
            .any(|name| data_type.starts_with(name))
    }

    fn condition_column(&self) -> UiConditionColumn {
        UiConditionColumn {
            name: self.name.clone(),
            data_type: self.data_type.clone(),
        }
    }
}

/// What the boxes can refer to on the open table.
#[derive(Debug, Clone)]
pub(super) struct FilterSchema {
    pub(super) columns: Vec<FilterColumn>,
    pub(super) driver: DriverType,
}

impl FilterSchema {
    pub(super) fn is_postgres(&self) -> bool {
        self.driver == DriverType::Postgres
    }

    /// Whether a number column can hold `value` although it is not a finite number.
    fn stores_in_number_column(&self, column: &FilterColumn, value: &str) -> bool {
        match self.driver {
            // SQLite keeps text it cannot convert in a column of any type.
            DriverType::SQLite => true,
            // NaN, Infinity and -Infinity.
            DriverType::Postgres => column.is_fractional() && is_special_number(value),
            _ => false,
        }
    }

    pub(super) fn column(&self, name: &str, exact: bool) -> Option<&FilterColumn> {
        if let Some(column) = self.columns.iter().find(|column| column.name == name) {
            return Some(column);
        }
        if exact {
            return None;
        }
        let mut matches = self
            .columns
            .iter()
            .filter(|column| column.name.eq_ignore_ascii_case(name));
        matches.next().filter(|_| matches.next().is_none())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FilterError {
    pub(super) message: String,
    /// The part of the text the message is about.
    pub(super) range: Range<usize>,
}

/// `Ok(None)` when the box is empty.
pub(super) fn parse_where(schema: &FilterSchema, text: &str) -> Result<Option<UiRowCondition>, FilterError> {
    let mut parser = Parser::new(schema, text);
    if parser.tokens.is_empty() {
        return Ok(None);
    }
    let condition = parser.any(0)?;
    parser.expect_end("Join conditions with AND or OR")?;
    Ok(Some(condition))
}

pub(super) fn parse_order(schema: &FilterSchema, text: &str) -> Result<Vec<UiTableDataSort>, FilterError> {
    let mut parser = Parser::new(schema, text);
    let mut sorts: Vec<UiTableDataSort> = Vec::new();
    if parser.tokens.is_empty() {
        return Ok(sorts);
    }
    loop {
        let start = parser.at;
        let column = parser.column()?.name.clone();
        if sorts.iter().any(|sort| sort.column == column) {
            return Err(parser.error_at(start, format!("{column} is already in the sort")));
        }
        let descending = parser.take_word("desc");
        if !descending {
            parser.take_word("asc");
        }
        sorts.push(UiTableDataSort { column, descending });
        if !parser.take_symbol(",") {
            break;
        }
    }
    parser.expect_end("Separate columns with a comma, each with ASC or DESC")?;
    Ok(sorts)
}

pub(super) fn order_text(sorts: &[UiTableDataSort]) -> String {
    sorts
        .iter()
        .map(|sort| {
            let direction = if sort.descending { "DESC" } else { "ASC" };
            format!("{} {direction}", column_text(&sort.column))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The column name as the parser reads it back, quoted only when needed.
pub(super) fn column_text(name: &str) -> String {
    let plain = matches!(tokenize(name).as_slice(), [Token { kind: TokenKind::Word(word), .. }] if word == name);
    if plain && !KEYWORDS.iter().any(|keyword| name.eq_ignore_ascii_case(keyword)) {
        name.to_owned()
    } else {
        format!("\"{}\"", name.replace('"', "\"\""))
    }
}

pub(super) fn text_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// `column = value`, or `column IS NULL` when there is no value.
pub(super) fn equals_text(column: &FilterColumn, value: Option<&str>) -> String {
    let name = column_text(&column.name);
    match value {
        None => format!("{name} IS NULL"),
        Some(value)
            if column.kind() == ColumnKind::Boolean
                || is_finite_number(value) && column.kind() == ColumnKind::Number =>
        {
            format!("{name} = {value}")
        }
        Some(value) => format!("{name} = {}", text_literal(value)),
    }
}

/// Adds `predicate` to a filter that already parses.
pub(super) fn with_predicate(schema: &FilterSchema, filter: &str, predicate: &str) -> String {
    match parse_where(schema, filter) {
        Ok(None) => predicate.to_owned(),
        Ok(Some(UiRowCondition::Any(_))) => format!("({}) AND {predicate}", filter.trim()),
        _ => format!("{} AND {predicate}", filter.trim()),
    }
}

struct Parser<'a> {
    schema: &'a FilterSchema,
    tokens: Vec<Token>,
    at: usize,
    length: usize,
}

impl<'a> Parser<'a> {
    fn new(schema: &'a FilterSchema, text: &str) -> Self {
        Self {
            schema,
            tokens: tokenize(text),
            at: 0,
            length: text.len(),
        }
    }

    fn any(&mut self, depth: usize) -> Result<UiRowCondition, FilterError> {
        let mut parts = vec![self.all(depth)?];
        while self.take_word("or") {
            parts.push(self.all(depth)?);
        }
        Ok(single_or(parts, UiRowCondition::Any))
    }

    fn all(&mut self, depth: usize) -> Result<UiRowCondition, FilterError> {
        let mut parts = vec![self.negatable(depth)?];
        while self.take_word("and") {
            parts.push(self.negatable(depth)?);
        }
        Ok(single_or(parts, UiRowCondition::All))
    }

    fn negatable(&mut self, depth: usize) -> Result<UiRowCondition, FilterError> {
        if depth > MAX_DEPTH {
            return Err(self.error("This filter is nested too deeply"));
        }
        if self.take_word("not") {
            return Ok(negated(self.negatable(depth + 1)?));
        }
        if self.take_symbol("(") {
            let inner = self.any(depth + 1)?;
            self.expect_symbol(")")?;
            return Ok(inner);
        }
        self.predicate()
    }

    fn predicate(&mut self) -> Result<UiRowCondition, FilterError> {
        let column = self.column()?;
        if self.take_word("is") {
            return self.null_test(column);
        }
        if let Some(operator) = self.take_operator() {
            return self.comparison(column, operator);
        }
        let negate = self.take_word("not");
        let condition = match self.word_comparison(column)? {
            Some(condition) => condition,
            None if !negate && column.kind() == ColumnKind::Boolean && self.at_predicate_end() => {
                compare(column, UiCompareOperator::Equals, "true".to_owned())
            }
            None => {
                return Err(self.error(format!(
                    "Expected a comparison after {}, such as =, IN, LIKE or IS NULL",
                    column.name
                )))
            }
        };
        Ok(if negate { negated(condition) } else { condition })
    }

    /// The comparisons spelled as words, which are also the ones that take NOT.
    fn word_comparison(&mut self, column: &FilterColumn) -> Result<Option<UiRowCondition>, FilterError> {
        let condition = if self.take_word("in") {
            self.list(column)?
        } else if self.take_word("between") {
            self.between(column)?
        } else if self.take_word("like") {
            self.like(column, false)?
        } else if self.take_word("ilike") {
            self.like(column, true)?
        } else {
            return Ok(None);
        };
        Ok(Some(condition))
    }

    fn null_test(&mut self, column: &FilterColumn) -> Result<UiRowCondition, FilterError> {
        let negate = self.take_word("not");
        if !self.take_word("null") {
            return Err(self.error("Expected NULL or NOT NULL after IS"));
        }
        let condition = UiRowCondition::IsNull(column.condition_column());
        Ok(if negate { negated(condition) } else { condition })
    }

    fn comparison(
        &mut self,
        column: &FilterColumn,
        operator: UiCompareOperator,
    ) -> Result<UiRowCondition, FilterError> {
        let operator_at = self.at - 1;
        self.require_comparable(column, operator_at)?;
        if !matches!(operator, UiCompareOperator::Equals | UiCompareOperator::NotEquals) {
            self.require_ordered(column, operator_at)?;
        }
        let value = self.literal(column)?;
        Ok(compare(column, operator, value))
    }

    fn list(&mut self, column: &FilterColumn) -> Result<UiRowCondition, FilterError> {
        self.require_comparable(column, self.at - 1)?;
        self.expect_symbol("(")?;
        let mut values = vec![self.literal(column)?];
        while self.take_symbol(",") {
            if values.len() == MAX_LIST_VALUES {
                return Err(self.error(format!("IN takes at most {MAX_LIST_VALUES} values here")));
            }
            values.push(self.literal(column)?);
        }
        self.expect_symbol(")")?;
        Ok(UiRowCondition::InList {
            column: column.condition_column(),
            values,
        })
    }

    fn between(&mut self, column: &FilterColumn) -> Result<UiRowCondition, FilterError> {
        let operator_at = self.at - 1;
        self.require_comparable(column, operator_at)?;
        self.require_ordered(column, operator_at)?;
        let low = self.literal(column)?;
        if !self.take_word("and") {
            return Err(self.error("Expected AND between the two BETWEEN values"));
        }
        let high = self.literal(column)?;
        Ok(UiRowCondition::All(vec![
            compare(column, UiCompareOperator::GreaterThanOrEqual, low),
            compare(column, UiCompareOperator::LessThanOrEqual, high),
        ]))
    }

    fn like(&mut self, column: &FilterColumn, case_insensitive: bool) -> Result<UiRowCondition, FilterError> {
        let operator_at = self.at - 1;
        if case_insensitive && !self.schema.is_postgres() {
            return Err(self.error_at(operator_at, "ILIKE is only available on PostgreSQL; use LIKE"));
        }
        if column.kind() == ColumnKind::Binary {
            return Err(self.error_at(operator_at, format!("{} holds binary data; use IS NULL", column.name)));
        }
        let Some(TokenKind::Text(pattern)) = self.peek().map(|token| token.kind.clone()) else {
            return Err(self.error("Expected a pattern in single quotes, such as '%text%'"));
        };
        if pattern.chars().rev().take_while(|character| *character == '\\').count() % 2 == 1 {
            return Err(self.error("A pattern cannot end with a single \\"));
        }
        self.at += 1;
        Ok(UiRowCondition::Like {
            column: column.condition_column(),
            pattern,
            case_insensitive,
        })
    }

    fn require_comparable(&self, column: &FilterColumn, operator_at: usize) -> Result<(), FilterError> {
        let hint = match column.kind() {
            ColumnKind::Json => "holds JSON; use LIKE or IS NULL",
            ColumnKind::Binary => "holds binary data; use IS NULL",
            _ => return Ok(()),
        };
        Err(self.error_at(operator_at, format!("{} {hint}", column.name)))
    }

    /// Only PostgreSQL orders enum values by their declaration.
    fn require_ordered(&self, column: &FilterColumn, operator_at: usize) -> Result<(), FilterError> {
        let ordered = match column.kind() {
            ColumnKind::Boolean => false,
            ColumnKind::Enum => self.schema.is_postgres(),
            _ => true,
        };
        if ordered {
            return Ok(());
        }
        Err(self.error_at(
            operator_at,
            format!("{} can only be compared with = or <>", column.name),
        ))
    }

    fn column(&mut self) -> Result<&'a FilterColumn, FilterError> {
        let (name, exact) = match self.peek().map(|token| &token.kind) {
            Some(TokenKind::Word(word)) if !KEYWORDS.iter().any(|keyword| word.eq_ignore_ascii_case(keyword)) => {
                (word.clone(), false)
            }
            Some(TokenKind::Quoted(name)) => (name.clone(), true),
            Some(TokenKind::Unclosed { quote, .. }) => return Err(self.error(format!("Missing closing {quote}"))),
            _ => return Err(self.error("Expected a column name")),
        };
        let Some(column) = self.schema.column(&name, exact) else {
            let followed_by_call = self.tokens.get(self.at + 1).is_some_and(|token| token.is_symbol("("));
            let message = if followed_by_call {
                "Functions are not supported in this box".to_owned()
            } else {
                format!("This table has no column \"{name}\"")
            };
            return Err(self.error(message));
        };
        self.at += 1;
        if self.peek().is_some_and(|token| token.is_symbol(".")) {
            return Err(self.error("Use the column name without its table"));
        }
        Ok(column)
    }

    fn literal(&mut self, column: &FilterColumn) -> Result<String, FilterError> {
        let start = self.at;
        let negative = self.take_symbol("-");
        let value = match self.peek().map(|token| token.kind.clone()) {
            Some(TokenKind::Number(number)) if negative => format!("-{number}"),
            _ if negative => return Err(self.error("Expected a number after -")),
            Some(TokenKind::Number(text) | TokenKind::Text(text)) => text,
            Some(TokenKind::Word(word)) if word.eq_ignore_ascii_case("true") => "true".to_owned(),
            Some(TokenKind::Word(word)) if word.eq_ignore_ascii_case("false") => "false".to_owned(),
            Some(TokenKind::Word(word)) if word.eq_ignore_ascii_case("null") => {
                return Err(self.error("Compare with NULL using IS NULL or IS NOT NULL"));
            }
            Some(TokenKind::Word(word)) => {
                return Err(self.error(format!("Put text values in single quotes: '{word}'")));
            }
            Some(TokenKind::Quoted(text)) => {
                return Err(self.error(format!("Put text values in single quotes: '{text}'")));
            }
            Some(TokenKind::Unclosed { quote, .. }) => return Err(self.error(format!("Missing closing {quote}"))),
            _ => return Err(self.error("Expected a value")),
        };
        self.at += 1;
        check_literal(self.schema, column, value).map_err(|message| FilterError {
            message,
            range: self.tokens[start].range.start..self.tokens[self.at - 1].range.end,
        })
    }

    fn take_operator(&mut self) -> Option<UiCompareOperator> {
        let TokenKind::Symbol(symbol) = self.peek()?.kind else {
            return None;
        };
        let operator = match symbol {
            "=" => UiCompareOperator::Equals,
            "<>" | "!=" => UiCompareOperator::NotEquals,
            "<" => UiCompareOperator::LessThan,
            "<=" => UiCompareOperator::LessThanOrEqual,
            ">" => UiCompareOperator::GreaterThan,
            ">=" => UiCompareOperator::GreaterThanOrEqual,
            _ => return None,
        };
        self.at += 1;
        Some(operator)
    }

    fn at_predicate_end(&self) -> bool {
        self.peek()
            .is_none_or(|token| token.is_word("and") || token.is_word("or") || token.is_symbol(")"))
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn take_word(&mut self, word: &str) -> bool {
        let found = self.peek().is_some_and(|token| token.is_word(word));
        self.at += usize::from(found);
        found
    }

    fn take_symbol(&mut self, symbol: &str) -> bool {
        let found = self.peek().is_some_and(|token| token.is_symbol(symbol));
        self.at += usize::from(found);
        found
    }

    fn expect_symbol(&mut self, symbol: &str) -> Result<(), FilterError> {
        if self.take_symbol(symbol) {
            Ok(())
        } else {
            Err(self.error(format!("Expected {symbol}")))
        }
    }

    fn expect_end(&self, hint: &str) -> Result<(), FilterError> {
        match self.peek().map(|token| &token.kind) {
            None => Ok(()),
            Some(TokenKind::Unclosed { quote, .. }) => Err(self.error(format!("Missing closing {quote}"))),
            Some(TokenKind::Symbol(")")) => Err(self.error("This ) has no matching (")),
            Some(_) => Err(self.error(hint)),
        }
    }

    fn error(&self, message: impl Into<String>) -> FilterError {
        self.error_at(self.at, message)
    }

    fn error_at(&self, token: usize, message: impl Into<String>) -> FilterError {
        FilterError {
            message: message.into(),
            range: self
                .tokens
                .get(token)
                .map_or(self.length..self.length, |token| token.range.clone()),
        }
    }
}

fn single_or(mut parts: Vec<UiRowCondition>, group: fn(Vec<UiRowCondition>) -> UiRowCondition) -> UiRowCondition {
    if parts.len() == 1 {
        parts.remove(0)
    } else {
        group(parts)
    }
}

fn negated(condition: UiRowCondition) -> UiRowCondition {
    UiRowCondition::Not(Box::new(condition))
}

fn compare(column: &FilterColumn, operator: UiCompareOperator, value: String) -> UiRowCondition {
    UiRowCondition::Compare {
        column: column.condition_column(),
        operator,
        value,
    }
}

fn is_finite_number(value: &str) -> bool {
    value.parse::<f64>().is_ok_and(f64::is_finite)
}

/// NaN and the infinities as PostgreSQL spells them; it takes no sign on NaN.
fn is_special_number(value: &str) -> bool {
    let is_nan = value.eq_ignore_ascii_case("nan");
    is_nan || value.parse::<f64>().is_ok_and(f64::is_infinite) && !value.contains(|c: char| c.is_ascii_digit())
}

/// The value in the form the column's type expects, or why it cannot be compared.
fn check_literal(schema: &FilterSchema, column: &FilterColumn, value: String) -> Result<String, String> {
    match column.kind() {
        ColumnKind::Number => {
            let number = value.trim();
            if is_finite_number(number) {
                Ok(number.to_owned())
            } else if schema.stores_in_number_column(column, &value) {
                Ok(value)
            } else {
                Err(format!(
                    "{} is a number column; '{number}' is not a number",
                    column.name
                ))
            }
        }
        ColumnKind::Boolean => match value.trim().to_ascii_lowercase().as_str() {
            "true" | "t" | "1" => Ok("true".to_owned()),
            "false" | "f" | "0" => Ok("false".to_owned()),
            _ => Err(format!("{} is true or false", column.name)),
        },
        ColumnKind::Enum if !column.enum_labels.contains(&value) => {
            Err(format!("'{value}' is not a {} value", column.data_type))
        }
        // PostgreSQL also reads words such as 'today'; elsewhere they would compare as text.
        ColumnKind::Temporal
            if !schema.is_postgres() && !value.starts_with(|character: char| character.is_ascii_digit()) =>
        {
            Err(format!("Write the {} value as 'YYYY-MM-DD HH:MM:SS'", column.name))
        }
        _ => Ok(value),
    }
}

#[cfg(test)]
#[path = "tests/row_filter_tests.rs"]
mod tests;
