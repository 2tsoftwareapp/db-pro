//! Session / active-query / admin monitoring model (#196 / #197 / #251).

use serde::{Deserialize, Serialize};

/// One backend / session row from the monitoring adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorSession {
    /// Provider backend identity (PostgreSQL `pid`). Required for cancel/terminate.
    pub backend_id: i64,
    pub database: Option<String>,
    pub username: Option<String>,
    pub application_name: Option<String>,
    pub client_addr: Option<String>,
    pub state: Option<String>,
    pub wait_event_type: Option<String>,
    pub wait_event: Option<String>,
    /// Query text (may be truncated by the adapter).
    pub query_text: Option<String>,
    /// Duration of the current query in milliseconds, when known.
    pub query_duration_ms: Option<u64>,
    pub backend_start: Option<String>,
    pub xact_start: Option<String>,
    pub query_start: Option<String>,
    /// Age of the open transaction in milliseconds (PostgreSQL).
    pub xact_age_ms: Option<u64>,
    /// Age of the backend session in milliseconds (PostgreSQL).
    pub backend_age_ms: Option<u64>,
    /// True when `state` is idle in transaction (distinct from active).
    pub idle_in_transaction: bool,
    /// True when this row is the monitoring connection itself.
    pub is_current: bool,
}

/// Lock row with optional blocker identity (#197).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorLock {
    pub locked_pid: i64,
    pub blocker_pid: Option<i64>,
    pub relation: Option<String>,
    pub lock_type: Option<String>,
    pub mode: Option<String>,
    pub granted: bool,
    pub waiting_ms: Option<u64>,
}

/// Relation size + scan counters. Sizes are exact byte counts (no float).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationSizeStat {
    pub schema: String,
    pub name: String,
    pub kind: String,
    pub total_bytes: u64,
    pub table_bytes: u64,
    pub index_bytes: u64,
    pub seq_scan: Option<u64>,
    pub idx_scan: Option<u64>,
    pub n_live_tup: Option<u64>,
    pub n_dead_tup: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ServerSummary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advisor: Option<Box<super::index_advisor::AdvisorReport>>,
    pub version: Option<String>,
    pub current_database: Option<String>,
    pub max_connections: Option<u64>,
    pub current_connections: Option<u64>,
    pub database_size_bytes: Option<u64>,
}

/// SQLite (and other local engines) expose file/pragma state instead of server sessions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LocalMonitorState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advisor: Option<Box<super::index_advisor::AdvisorReport>>,
    pub journal_mode: Option<String>,
    pub page_count: Option<u64>,
    pub page_size: Option<u64>,
    pub freelist_count: Option<u64>,
    pub file_size_bytes: Option<u64>,
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaintenanceAction {
    Vacuum,
    Analyze,
    VacuumAnalyze,
}

impl MaintenanceAction {
    pub fn as_label(self) -> &'static str {
        match self {
            Self::Vacuum => "VACUUM",
            Self::Analyze => "ANALYZE",
            Self::VacuumAnalyze => "VACUUM ANALYZE",
        }
    }
}

/// Explicit one-shot requests. Background polling only uses ordinary sort keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdvisorTarget {
    Statement { queryid: i64, userid: i64, dbid: i64 },
    Inventory,
    LatestSqliteSelect,
}

/// Sort key for `pg_stat_statements` workload rows (#251).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StatStatementSort {
    #[default]
    TotalTime,
    MeanTime,
    SharedReads,
    Advisor(AdvisorTarget),
    Calls,
    Rows,
}

impl StatStatementSort {
    pub fn as_label(self) -> &'static str {
        match self {
            Self::TotalTime => "total time",
            Self::MeanTime => "mean time",
            Self::Advisor(_) => "index advisor",
            Self::SharedReads => "shared reads",
            Self::Calls => "calls",
            Self::Rows => "rows",
        }
    }
}

/// One normalized statement from `pg_stat_statements` (#251).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StatStatement {
    pub queryid: Option<i64>,
    pub userid: Option<i64>,
    pub dbid: Option<i64>,
    pub database: Option<String>,
    pub username: Option<String>,
    /// Normalized query text (no bind values — as exposed by the extension).
    pub query: String,
    pub calls: u64,
    /// Total execution time in milliseconds.
    pub total_time_ms: f64,
    pub mean_time_ms: f64,
    pub min_time_ms: f64,
    pub max_time_ms: f64,
    pub rows: u64,
    pub shared_blks_hit: u64,
    pub shared_blks_read: u64,
    pub shared_blks_dirtied: u64,
    pub shared_blks_written: u64,
    pub local_blks_hit: u64,
    pub local_blks_read: u64,
    pub temp_blks_read: u64,
    pub temp_blks_written: u64,
}

/// Workload snapshot from `pg_stat_statements` (#251).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatStatementsSnapshot {
    pub extension_present: bool,
    pub extension_version: Option<String>,
    /// Actionable message when the extension is missing or unsupported.
    pub message: String,
    pub statements: Vec<StatStatement>,
    pub sort: StatStatementSort,
    pub fetched_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonitoringSnapshot {
    pub connection_id: String,
    pub driver: String,
    pub sessions: Vec<MonitorSession>,
    pub locks: Vec<MonitorLock>,
    /// Set when the lock query fails. An empty lock list alone is not a failure.
    #[serde(default)]
    pub lock_error: Option<String>,
    pub relation_sizes: Vec<RelationSizeStat>,
    pub server: Option<ServerSummary>,
    pub local: Option<LocalMonitorState>,
    /// PostgreSQL `pg_stat_statements` workload (#251). `None` for non-PG drivers.
    pub workload: Option<StatStatementsSnapshot>,
    pub fetched_at_ms: u64,
    pub message: String,
}

impl MonitoringSnapshot {
    pub fn active_queries(&self) -> Vec<&MonitorSession> {
        self.sessions
            .iter()
            .filter(|s| {
                let state = s.state.as_deref().unwrap_or("");
                !state.eq_ignore_ascii_case("idle")
                    && !s.idle_in_transaction
                    && s.query_text.as_ref().is_some_and(|q| !q.is_empty())
            })
            .collect()
    }

    pub fn idle_in_transaction_sessions(&self) -> Vec<&MonitorSession> {
        self.sessions.iter().filter(|s| s.idle_in_transaction).collect()
    }

    pub fn blocking_locks(&self) -> Vec<&MonitorLock> {
        self.locks
            .iter()
            .filter(|l| !l.granted || l.blocker_pid.is_some())
            .collect()
    }
}

/// Format byte counts without precision loss (exact integer, human units).
pub fn format_bytes_exact(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * KIB;
    const GIB: u64 = 1024 * MIB;
    if bytes >= GIB {
        format!("{}.{:02} GiB ({bytes} B)", bytes / GIB, (bytes % GIB) * 100 / GIB)
    } else if bytes >= MIB {
        format!("{}.{:02} MiB ({bytes} B)", bytes / MIB, (bytes % MIB) * 100 / MIB)
    } else if bytes >= KIB {
        format!("{}.{:02} KiB ({bytes} B)", bytes / KIB, (bytes % KIB) * 100 / KIB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
#[path = "tests/monitoring_tests.rs"]
mod tests;
