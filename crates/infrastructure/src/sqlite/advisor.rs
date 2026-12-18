//! SQLite recommendations require an observed scan. Statistics are never collected automatically.
use db_pro_core::domain::connection::{ConnectionHandle, DriverType};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::index_advisor::{
    sqlite_scan_candidates, validate_select, AdvisorReport, Evaluation, Recommendation,
};
use db_pro_core::domain::query::{CellValue, QueryParam};
use db_pro_core::ports::DbConnector;

pub async fn analyze(
    connector: &dyn DbConnector,
    handle: &ConnectionHandle,
    sql: &str,
) -> Result<AdvisorReport, DbError> {
    validate_select(sql, DriverType::SQLite)?;
    let plan = connector.explain(handle, sql, &[], false).await?;
    let rows = plan
        .as_array()
        .ok_or_else(|| DbError::QueryFailed("Missing SQLite plan".into()))?;
    let mut report = AdvisorReport {
        fingerprint: db_pro_core::domain::index_advisor::fingerprint(sql),
        ..Default::default()
    };
    let mut scans = vec![];
    let mut observed_tables = std::collections::BTreeSet::new();
    for row in rows {
        let detail = row["detail"]
            .as_str()
            .ok_or_else(|| DbError::QueryFailed("Missing plan detail".into()))?;
        if let Some(name) = detail.strip_prefix("SCAN ") {
            let trimmed = name.strip_prefix("TABLE ").unwrap_or(name);
            scans.push(trimmed);
            if let Some(table) = trimmed.split_whitespace().next() {
                observed_tables.insert(table.to_owned());
            }
        } else if let Some(name) = detail.strip_prefix("SEARCH ") {
            let trimmed = name.strip_prefix("TABLE ").unwrap_or(name);
            if let Some(table) = trimmed.split_whitespace().next() {
                observed_tables.insert(table.to_owned());
            }
        }
        report.findings.push(detail.to_owned());
    }
    append_sqlite_stats(connector, handle, &observed_tables, &mut report.findings).await?;
    for key in sqlite_scan_candidates(sql, &scans) {
        if !key.schema.is_empty() && key.schema != "main" {
            return Err(DbError::Unsupported("Only the main SQLite schema is supported".into()));
        }
        let param = QueryParam::Text(key.table.clone());
        if !covered(connector, handle, param, &key.columns).await? {
            report.recommendations.push(Recommendation {
                ddl: key.create_sql(DriverType::SQLite)?,
                evaluation: Evaluation::new(None, None),
            });
        }
    }
    Ok(report)
}

async fn append_sqlite_stats(
    connector: &dyn DbConnector,
    handle: &ConnectionHandle,
    observed_tables: &std::collections::BTreeSet<String>,
    findings: &mut Vec<String>,
) -> Result<(), DbError> {
    let has_stats = !connector
        .query(
            handle,
            "SELECT 1 FROM main.sqlite_schema WHERE name='sqlite_stat1'",
            &[],
        )
        .await?
        .rows
        .is_empty();
    if !has_stats {
        findings.push("No sqlite_stat1 statistics available".into());
        return Ok(());
    }
    for table in observed_tables {
        let param = QueryParam::Text(table.clone());
        let stats = connector
            .query(
                handle,
                "SELECT stat FROM main.sqlite_stat1 WHERE tbl=? COLLATE NOCASE LIMIT 1",
                std::slice::from_ref(&param),
            )
            .await?;
        if let Some(CellValue::Text(stat)) = stats.rows.first().and_then(|row| row.0.first()) {
            findings.push(format!("{table} · sqlite_stat1 {stat}"));
        }
    }
    Ok(())
}

async fn covered(
    connector: &dyn DbConnector,
    handle: &ConnectionHandle,
    table: QueryParam,
    keys: &[String],
) -> Result<bool, DbError> {
    let result = connector
        .query(
            handle,
            r#"SELECT i.name, c.name
        FROM pragma_index_list(?, 'main') i JOIN pragma_index_info(i.name, 'main') c
        WHERE i.partial=0 ORDER BY i.name,c.seqno"#,
            &[table],
        )
        .await?;
    let mut indexes = std::collections::BTreeMap::new();
    for row in &result.rows {
        if let [CellValue::Text(name), column] = row.0.as_slice() {
            indexes.entry(name).or_insert_with(Vec::new).push(column);
        }
    }
    Ok(indexes.values().any(|cols| {
        cols.len() >= keys.len()
            && keys
                .iter()
                .zip(cols)
                .all(|(key, col)| matches!(col,CellValue::Text(name) if name.eq_ignore_ascii_case(key)))
    }))
}

#[cfg(test)]
#[path = "tests/advisor_tests.rs"]
mod tests;
