//! Read-only index analysis. SQL returned here is for review, never execution.
use super::connection::DriverType;
use super::error::DbError;
use super::explain_plan::parse_postgres_explain_json;
use super::monitoring::{StatStatement, StatStatementSort};
use super::safety::{split_statements_for_driver, validate_against_policy_for_driver, ConnectionSafetyPolicy};
use super::sql_syntax::{tokenize_sql, SqlSyntaxDialect, SqlTokenKind};
use super::synthetic_data::{qualify_table, quote_ident};
use sha2::{Digest, Sha256};

#[path = "index_predicates.rs"]
mod predicates;
pub use predicates::{candidates, sqlite_scan_candidates};

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Default)]
pub struct AdvisorReport {
    pub fingerprint: String,
    pub error: Option<String>,
    pub findings: Vec<String>,
    pub recommendations: Vec<Recommendation>,
    pub cleanup: Vec<Cleanup>,
    pub cost: Option<f64>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Recommendation {
    pub ddl: String,
    pub evaluation: Evaluation,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confidence {
    HypoPg,
    HeuristicLow,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Evaluation {
    pub confidence: Confidence,
    pub before: Option<f64>,
    pub after: Option<f64>,
    pub cost_reduction_pct: Option<f64>,
}

impl Evaluation {
    pub fn new(before: Option<f64>, after: Option<f64>) -> Self {
        let before = before.filter(|v| v.is_finite() && *v > 0.);
        let after = after.filter(|v| v.is_finite() && *v >= 0.);
        let reduction = before
            .zip(after)
            .map(|(a, b)| (a - b) / a * 100.)
            .filter(|v| v.is_finite());
        Self {
            confidence: if reduction.is_some() {
                Confidence::HypoPg
            } else {
                Confidence::HeuristicLow
            },
            before,
            after,
            cost_reduction_pct: reduction,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub schema: String,
    pub table: String,
    pub columns: Vec<String>,
    pub include: Vec<String>,
    pub null_filter: Option<String>,
}

fn valid_identifier(name: &str) -> Result<(), DbError> {
    if name.is_empty() || name.contains('\0') {
        return Err(DbError::Validation("Invalid index identifier".into()));
    }
    Ok(())
}

fn column_list(names: &[String]) -> String {
    names
        .iter()
        .map(|name| quote_ident(name))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Candidate {
    /// Only compare complete, ordinary btree keys in the same relation.
    pub fn covered_by(&self, existing: &[String]) -> bool {
        existing.starts_with(&self.columns)
    }

    fn validate(&self) -> Result<(), DbError> {
        if self.columns.is_empty() {
            return Err(DbError::Validation("Index needs at least one key".into()));
        }
        for name in std::iter::once(&self.table)
            .chain(&self.columns)
            .chain(&self.include)
            .chain(&self.null_filter)
        {
            valid_identifier(name)?;
        }
        if !self.schema.is_empty() {
            valid_identifier(&self.schema)?;
        }
        Ok(())
    }

    pub fn create_sql(&self, driver: DriverType) -> Result<String, DbError> {
        let pg = match driver {
            DriverType::Postgres => true,
            DriverType::SQLite => false,
            _ => {
                return Err(DbError::Unsupported(
                    "Index advisor supports PostgreSQL and SQLite".into(),
                ))
            }
        };
        self.validate()?;
        let mut suffix = String::new();
        if pg && !self.include.is_empty() {
            suffix.push_str(&format!(" INCLUDE ({})", column_list(&self.include)));
        }
        if let Some(name) = &self.null_filter {
            suffix.push_str(&format!(" WHERE {} IS NULL", quote_ident(name)));
        }
        let table = qualify_table(if pg { &self.schema } else { "" }, &self.table);
        let definition = format!("ON {table} ({}){suffix}", column_list(&self.columns));
        let digest = hex::encode(Sha256::digest(definition.as_bytes()));
        let name = qualify_table(
            if pg { "" } else { &self.schema },
            &format!("idx_advisor_{}", &digest[..12]),
        );
        let concurrent = if pg { "CONCURRENTLY " } else { "" };
        Ok(format!("CREATE INDEX {concurrent}{name} {definition};"))
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Cleanup {
    pub schema: String,
    pub name: String,
    pub bytes: u64,
    pub reasons: Vec<String>,
}

impl Cleanup {
    pub fn drop_preview(&self, confirmed: bool) -> Result<String, DbError> {
        if !confirmed {
            return Err(DbError::Validation("Confirm destructive index removal first".into()));
        }
        valid_identifier(&self.schema)?;
        valid_identifier(&self.name)?;
        Ok(format!(
            "DROP INDEX CONCURRENTLY {};",
            qualify_table(&self.schema, &self.name)
        ))
    }
}

pub fn postgres_plan(value: &serde_json::Value) -> Result<AdvisorReport, DbError> {
    let plan = parse_postgres_explain_json(value)
        .filter(|plan| plan.root.node_type != "Unknown")
        .ok_or_else(|| DbError::QueryFailed("Invalid PostgreSQL plan".into()))?;
    Ok(AdvisorReport {
        cost: plan.root.total_cost,
        findings: plan
            .findings
            .into_iter()
            .filter(|f| f.code != "plan.expensive-node")
            .map(|f| f.message)
            .collect(),
        ..Default::default()
    })
}

pub fn validate_select(sql: &str, driver: DriverType) -> Result<(), DbError> {
    if sql.len() > 65536 || sql.contains('\0') || split_statements_for_driver(sql, driver).len() != 1 {
        return Err(DbError::Validation("Provide one SELECT up to 64 KiB".into()));
    }
    validate_against_policy_for_driver(sql, &ConnectionSafetyPolicy::read_only(), driver)
        .map_err(DbError::Validation)?;
    let words = predicates::tokens(sql, driver);
    if words.first().is_none_or(|word| word != "select") || words.iter().any(|word| word == "into") {
        return Err(DbError::Validation(
            "Index advisor requires a SELECT without INTO".into(),
        ));
    }
    Ok(())
}

pub fn fingerprint(sql: &str) -> String {
    predicates::tokens(sql, DriverType::Postgres).join(" ")
}

pub fn rank_workload(rows: &[StatStatement], sort: StatStatementSort) -> Vec<StatStatement> {
    let mut groups = std::collections::BTreeMap::new();
    for row in rows {
        // PostgreSQL IDs distinguish otherwise identical text resolved under different search paths.
        let key = (row.dbid, row.userid, row.queryid, fingerprint(&row.query));
        groups
            .entry(key)
            .and_modify(|group: &mut StatStatement| {
                group.calls = group.calls.saturating_add(row.calls);
                group.total_time_ms += row.total_time_ms;
                group.mean_time_ms = group.total_time_ms / group.calls.max(1) as f64;
                group.rows = group.rows.saturating_add(row.rows);
                group.min_time_ms = group.min_time_ms.min(row.min_time_ms);
                group.max_time_ms = group.max_time_ms.max(row.max_time_ms);
                group.shared_blks_read = group.shared_blks_read.saturating_add(row.shared_blks_read);
                group.shared_blks_hit = group.shared_blks_hit.saturating_add(row.shared_blks_hit);
                group.shared_blks_dirtied = group.shared_blks_dirtied.saturating_add(row.shared_blks_dirtied);
                group.shared_blks_written = group.shared_blks_written.saturating_add(row.shared_blks_written);
                group.local_blks_read = group.local_blks_read.saturating_add(row.local_blks_read);
                group.local_blks_hit = group.local_blks_hit.saturating_add(row.local_blks_hit);
                group.temp_blks_read = group.temp_blks_read.saturating_add(row.temp_blks_read);
                group.temp_blks_written = group.temp_blks_written.saturating_add(row.temp_blks_written);
            })
            .or_insert_with(|| row.clone());
    }
    let mut ranked: Vec<_> = groups.into_values().collect();
    ranked.sort_by(|a, b| match sort {
        StatStatementSort::TotalTime | StatStatementSort::Advisor(_) => b.total_time_ms.total_cmp(&a.total_time_ms),
        StatStatementSort::MeanTime => b.mean_time_ms.total_cmp(&a.mean_time_ms),
        StatStatementSort::Calls => b.calls.cmp(&a.calls),
        StatStatementSort::SharedReads => b.shared_blks_read.cmp(&a.shared_blks_read),
        StatStatementSort::Rows => b.rows.cmp(&a.rows),
    });
    ranked
}

#[cfg(test)]
#[path = "tests/index_advisor_tests.rs"]
mod tests;
