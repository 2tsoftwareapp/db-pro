//! Dialect-aware SQL syntax tokenization and lint diagnostics.

mod keywords;
mod lexer;
mod lint;

use std::collections::BTreeSet;

pub use self::lexer::tokenize_sql;
pub use self::lint::scan_sql_diagnostics;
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
            DriverType::Mysql
            | DriverType::SqlServer
            | DriverType::Oracle
            | DriverType::MongoDb
            | DriverType::DuckDb => Self::Generic,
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
    pub(super) fn new(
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

    pub(super) fn with_fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }
}

#[cfg(test)]
#[path = "tests/sql_syntax_tests.rs"]
mod tests;
