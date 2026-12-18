//! Planner-only advisor. Each what-if uses a disposable backend so even a
//! cancelled request cannot leave hypothetical indexes in the connection pool.
use crate::error::from_sqlx;
use db_pro_core::domain::connection::{ConnectionHandle, DriverType};
use db_pro_core::domain::error::DbError;
use db_pro_core::domain::index_advisor::{
    candidates, postgres_plan, validate_select, AdvisorReport, Candidate, Cleanup, Evaluation, Recommendation,
};
use db_pro_core::domain::query::{CellValue, QueryParam};
use db_pro_core::domain::synthetic_data::{qualify_table, quote_ident};
use db_pro_core::ports::DbConnector;
use sqlx::{Connection, PgConnection, PgPool};

const HYPOPG: &str = "SELECT n.nspname::text FROM pg_catalog.pg_extension e
    JOIN pg_catalog.pg_namespace n ON n.oid=e.extnamespace WHERE e.extname='hypopg'";

const COVERAGE: &str = r#"
SELECT n.nspname::text, COALESCE((
    SELECT json_agg(keys)::text FROM (
        SELECT ARRAY(SELECT a.attname::text FROM unnest(i.indkey) WITH ORDINALITY k(num,pos)
            JOIN pg_catalog.pg_attribute a ON a.attrelid=t.oid AND a.attnum=k.num
            WHERE k.pos<=i.indnkeyatts ORDER BY k.pos) AS keys
        FROM pg_catalog.pg_index i
        JOIN pg_catalog.pg_class ix ON ix.oid=i.indexrelid
        JOIN pg_catalog.pg_am am ON am.oid=ix.relam
        WHERE i.indrelid=t.oid AND i.indisvalid AND i.indexprs IS NULL
            AND (i.indpred IS NULL OR pg_catalog.pg_get_expr(i.indpred,t.oid)
                 = '(' || pg_catalog.quote_ident($3::text) || ' IS NULL)')
            AND am.amname='btree'
    ) existing
),'[]')
FROM pg_catalog.pg_class t JOIN pg_catalog.pg_namespace n ON t.relnamespace=n.oid
WHERE t.oid=pg_catalog.to_regclass($1) AND t.relkind='r' AND t.relpersistence<>'t'
    AND n.nspname NOT IN ('pg_catalog','information_schema')
    AND NOT EXISTS (SELECT 1 FROM json_array_elements_text($2::json) wanted
        WHERE NOT EXISTS (SELECT 1 FROM pg_catalog.pg_attribute a WHERE a.attrelid=t.oid
            AND a.attname=wanted.value AND a.attnum>0 AND NOT a.attisdropped))
"#;

// Compare complete definitions including key order, INCLUDE, collation and
// opclasses. Never recommend dropping unique, constraint or partition indexes.
const CLEANUP: &str = r#"
WITH inventory AS (
 SELECT s.schemaname::text AS ns,s.indexrelname::text AS name,s.idx_scan,
    pg_catalog.pg_relation_size(ix.oid) AS bytes,
    row_number() OVER (PARTITION BY i.indrelid,i.indkey::text,i.indnkeyatts,
        i.indcollation::text,i.indclass::text,i.indoption::text
        ORDER BY s.idx_scan DESC,ix.oid) AS copy_number,
    ix.reltuples::float8 * (24 + (SELECT sum(st.avg_width) FROM pg_catalog.pg_stats st
        JOIN pg_catalog.pg_attribute a ON a.attname=st.attname AND a.attrelid=s.relid
        WHERE st.schemaname=s.schemaname AND st.tablename=s.relname AND a.attnum=ANY(i.indkey)
        HAVING count(*)=i.indnatts)) AS estimated_bytes
 FROM pg_catalog.pg_stat_user_indexes s
 JOIN pg_catalog.pg_index i ON i.indexrelid=s.indexrelid
 JOIN pg_catalog.pg_class ix ON ix.oid=s.indexrelid
 JOIN pg_catalog.pg_am am ON am.oid=ix.relam
 WHERE am.amname='btree' AND ix.relkind='i' AND NOT ix.relispartition
    AND i.indisvalid AND NOT i.indisunique AND NOT i.indisexclusion AND NOT i.indisreplident
    AND NOT i.indisclustered AND i.indpred IS NULL AND i.indexprs IS NULL
    AND NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint c WHERE c.conindid=ix.oid)
)
SELECT ns,name,bytes,idx_scan=0,copy_number>1,
    COALESCE(bytes>1048576 AND estimated_bytes>0 AND bytes>estimated_bytes*3,false)
FROM inventory WHERE idx_scan=0 OR copy_number>1 OR
    (bytes>1048576 AND estimated_bytes>0 AND bytes>estimated_bytes*3)
ORDER BY bytes DESC LIMIT 50
"#;

fn cleanup(row: &[CellValue]) -> Result<Cleanup, DbError> {
    use CellValue::{Bool, Int64, Text};
    let [Text(schema), Text(name), Int64(size), Bool(unused), Bool(duplicate), Bool(bloat)] = row else {
        return Err(DbError::QueryFailed("Unexpected index statistics".into()));
    };
    let mut reasons = vec![];
    if *unused {
        reasons.push("Unused since statistics reset".into());
    }
    if *duplicate {
        reasons.push("Duplicate btree".into());
    }
    if *bloat {
        reasons.push("Possible bloat (>3× estimated size) · consider REINDEX".into());
    }
    Ok(Cleanup {
        schema: schema.clone(),
        name: name.clone(),
        bytes: size.unsigned_abs(),
        reasons,
    })
}

async fn uncovered(
    connector: &dyn DbConnector,
    handle: &ConnectionHandle,
    key: &mut Candidate,
) -> Result<bool, DbError> {
    let columns: Vec<_> = key.columns.iter().chain(&key.include).chain(&key.null_filter).collect();
    let params = [
        QueryParam::Text(qualify_table(&key.schema, &key.table)),
        QueryParam::Text(serde_json::to_string(&columns).map_err(|e| DbError::Internal(e.to_string()))?),
        key.null_filter
            .clone()
            .map(QueryParam::Text)
            .unwrap_or(QueryParam::Null),
    ];
    let result = connector.query(handle, COVERAGE, &params).await?;
    let Some(row) = result.rows.first() else {
        return Ok(false);
    };
    let [CellValue::Text(schema), CellValue::Text(indexes)] = row.0.as_slice() else {
        return Err(DbError::QueryFailed("Unexpected PostgreSQL index metadata".into()));
    };
    let keys: Vec<Vec<String>> = serde_json::from_str(indexes).map_err(|e| DbError::QueryFailed(e.to_string()))?;
    key.schema.clone_from(schema);
    Ok(!keys.iter().any(|cols| key.covered_by(cols)))
}

pub async fn analyze(
    connector: &dyn DbConnector,
    handle: &ConnectionHandle,
    target: db_pro_core::domain::monitoring::AdvisorTarget,
) -> Result<AdvisorReport, DbError> {
    use db_pro_core::domain::monitoring::AdvisorTarget;
    let statement = match target {
        AdvisorTarget::Inventory => None,
        AdvisorTarget::Statement { queryid, userid, dbid } => {
            let result = connector
                .query(
                    handle,
                    "SELECT query FROM pg_stat_statements s
                JOIN pg_catalog.pg_database d ON d.oid=s.dbid
                WHERE queryid=$1 AND userid::bigint=$2 AND dbid::bigint=$3
                AND d.datname=current_database() LIMIT 1",
                    &[
                        QueryParam::Int64(queryid),
                        QueryParam::Int64(userid),
                        QueryParam::Int64(dbid),
                    ],
                )
                .await?;
            let Some(CellValue::Text(query)) = result.rows.first().and_then(|row| row.0.first()).cloned() else {
                return Err(DbError::Validation("Statement is unavailable in this database".into()));
            };
            Some(query)
        }
        _ => return Err(DbError::Unsupported("PostgreSQL requires a workload statement".into())),
    };
    let mut report = AdvisorReport::default();
    if let Some(sql) = statement.as_deref() {
        validate_select(sql, DriverType::Postgres)?;
        let plan = ADVISOR.scope(None, connector.explain(handle, sql, &[], false)).await?;
        report = postgres_plan(&plan)?;
        report.fingerprint = db_pro_core::domain::index_advisor::fingerprint(sql);
        recommend(connector, handle, sql, &mut report).await?;
    }
    let inventory = connector.query(handle, CLEANUP, &[]).await?;
    report.cleanup = inventory
        .rows
        .iter()
        .map(|row| cleanup(&row.0))
        .collect::<Result<_, _>>()?;
    Ok(report)
}

async fn recommend(
    connector: &dyn DbConnector,
    handle: &ConnectionHandle,
    sql: &str,
    report: &mut AdvisorReport,
) -> Result<(), DbError> {
    let extension = connector.query(handle, HYPOPG, &[]).await?;
    let schema = match extension.rows.first().map(|row| row.0.as_slice()) {
        Some([CellValue::Text(name)]) => Some(quote_ident(name)),
        None => None,
        _ => return Err(DbError::QueryFailed("Invalid HypoPG extension metadata".into())),
    };
    for mut key in candidates(sql, DriverType::Postgres) {
        if !uncovered(connector, handle, &mut key).await? {
            continue;
        }
        let ddl = key.create_sql(DriverType::Postgres)?;
        let mut after = None;
        if let Some(ns) = &schema {
            let proposal = (ns.clone(), ddl.replacen("CONCURRENTLY ", "", 1));
            match ADVISOR
                .scope(Some(proposal), connector.explain(handle, sql, &[], false))
                .await
            {
                Ok(plan) => after = postgres_plan(&plan)?.cost,
                Err(err) => report
                    .findings
                    .push(format!("HypoPG unavailable for this proposal · {err}")),
            }
        }
        report.recommendations.push(Recommendation {
            ddl,
            evaluation: Evaluation::new(report.cost, after),
        });
    }
    Ok(())
}

// The existing composite connector forwards EXPLAIN to its active provider.
// Limit this context to a single call, like the editor's task-local schema.
tokio::task_local! {
    static ADVISOR: Option<(String,String)>;
}

pub(super) fn requested() -> bool {
    ADVISOR.try_with(|_| ()).is_ok()
}

pub(super) async fn explain(pool: &PgPool, sql: &str) -> Result<serde_json::Value, DbError> {
    let mut conn = pool.acquire().await.map_err(from_sqlx)?;
    conn.close_on_drop();
    let mut tx = conn.begin().await.map_err(from_sqlx)?;
    sqlx::query("SET TRANSACTION READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(from_sqlx)?;
    let proposal = ADVISOR.with(Clone::clone);
    if let Some((ns, ddl)) = &proposal {
        let create = format!("SELECT * FROM {ns}.hypopg_create_index($1::text)");
        sqlx::query(sqlx::AssertSqlSafe(create))
            .bind(ddl)
            .fetch_one(&mut *tx)
            .await
            .map_err(from_sqlx)?;
    }
    let result = estimate(&mut tx, sql).await?;
    if let Some((ns, _)) = proposal {
        sqlx::query(sqlx::AssertSqlSafe(format!("SELECT {ns}.hypopg_reset()")))
            .execute(&mut *tx)
            .await
            .map_err(from_sqlx)?;
    }
    tx.rollback().await.map_err(from_sqlx)?;
    Ok(result)
}

async fn estimate(conn: &mut PgConnection, sql: &str) -> Result<serde_json::Value, DbError> {
    // pg_stat_statements omits the original values. Use a generic plan so a
    // dummy NULL cannot make the planner fold a filter to constant false.
    let statement = if sql.contains('$') {
        sqlx::query("SET LOCAL plan_cache_mode=force_generic_plan")
            .execute(&mut *conn)
            .await
            .map_err(from_sqlx)?;
        sqlx::query(sqlx::AssertSqlSafe(format!("PREPARE dbpro_advisor AS {sql}")))
            .execute(&mut *conn)
            .await
            .map_err(from_sqlx)?;
        let count: i32 = sqlx::query_scalar(
            "SELECT cardinality(parameter_types) FROM pg_catalog.pg_prepared_statements
            WHERE name='dbpro_advisor'",
        )
        .fetch_one(&mut *conn)
        .await
        .map_err(from_sqlx)?;
        if count == 0 {
            "EXECUTE dbpro_advisor".into()
        } else {
            format!("EXECUTE dbpro_advisor({})", vec!["NULL"; count as usize].join(","))
        }
    } else {
        sql.to_owned()
    };
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!("EXPLAIN (FORMAT JSON) {statement}")))
        .fetch_one(conn)
        .await
        .map_err(from_sqlx)
}

#[cfg(test)]
#[path = "tests/advisor_tests.rs"]
mod tests;
