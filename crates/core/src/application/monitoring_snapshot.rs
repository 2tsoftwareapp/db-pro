use crate::domain::connection::{ConnectionId, DriverType};
use crate::domain::error::DbError;
use crate::domain::monitoring::MonitoringSnapshot;

use super::{now_ms, MonitoringService};

pub(super) async fn execute(
    service: &MonitoringService,
    connection_id: &ConnectionId,
    sort: crate::domain::monitoring::StatStatementSort,
) -> Result<MonitoringSnapshot, DbError> {
    let driver = service.driver(connection_id).await?;
    let port = service.port_for(driver)?;
    let handle = service
        .registry
        .get(connection_id)
        .ok_or_else(|| DbError::ConnectionFailed(format!("connection {connection_id} is not active")))?;

    let sessions = match driver {
        DriverType::Postgres => port.list_sessions(&handle).await?,
        DriverType::SQLite => Vec::new(),
        DriverType::Mysql => unreachable!("port_for rejects mysql"),
        DriverType::SqlServer => unreachable!("port_for rejects sql server"),
        DriverType::Oracle => unreachable!("port_for rejects oracle"),
        DriverType::MongoDb => unreachable!("port_for rejects MongoDB"),
        DriverType::DuckDb => unreachable!("port_for rejects DuckDB"),
    };
    let local = match driver {
        DriverType::SQLite => port.local_state(&handle).await?,
        DriverType::Postgres => None,
        DriverType::Mysql => None,
        DriverType::SqlServer => None,
        DriverType::Oracle => None,
        DriverType::MongoDb => None,
        DriverType::DuckDb => None,
    };
    let (locks, lock_error, relation_sizes, server) = match driver {
        DriverType::Postgres => {
            // A failed lock query must stay visible. An empty list is only a successful read.
            let (locks, lock_error) = match port.list_locks(&handle).await {
                Ok(locks) => (locks, None),
                Err(error) => {
                    // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                    tracing::warn!(connection_id = %connection_id, %error, "monitoring: list_locks failed");
                    (Vec::new(), Some(error.to_string()))
                }
            };
            let relation_sizes = match port.relation_sizes(&handle, 40).await {
                Ok(sizes) => sizes,
                Err(error) => {
                    // cc-scan:allow LINE_TOO_LONG — literal must not wrap
                    tracing::warn!(connection_id = %connection_id, %error, "monitoring: relation_sizes failed — panel renders without size data");
                    Vec::new()
                }
            };
            let server = port.server_summary(&handle).await.unwrap_or(None);
            (locks, lock_error, relation_sizes, server)
        }
        DriverType::SQLite => (Vec::new(), None, Vec::new(), None),
        DriverType::Mysql => unreachable!("port_for rejects mysql"),
        DriverType::SqlServer => unreachable!("port_for rejects sql server"),
        DriverType::Oracle => unreachable!("port_for rejects oracle"),
        DriverType::MongoDb => unreachable!("port_for rejects MongoDB"),
        DriverType::DuckDb => unreachable!("port_for rejects DuckDB"),
    };

    let workload = match driver {
        DriverType::Postgres => Some(port.stat_statements(&handle, sort, 100).await.unwrap_or_else(|err| {
            crate::domain::monitoring::StatStatementsSnapshot {
                extension_present: false,
                extension_version: None,
                message: format!("Could not load pg_stat_statements: {err}"),
                statements: Vec::new(),
                sort,
                fetched_at_ms: now_ms(),
            }
        })),
        DriverType::SQLite | DriverType::Mysql => None,
        DriverType::SqlServer => None,
        DriverType::Oracle => None,
        DriverType::MongoDb => None,
        DriverType::DuckDb => None,
    };

    let message = match driver {
        DriverType::Postgres => format!(
            "{} session(s) · {} lock row(s) · {} relation(s) · workload {}",
            sessions.len(),
            locks.len(),
            relation_sizes.len(),
            workload
                .as_ref()
                .map(|w| {
                    if w.extension_present {
                        format!("{} statement(s)", w.statements.len())
                    } else {
                        "extension missing".into()
                    }
                })
                .unwrap_or_else(|| "n/a".into())
        ),
        DriverType::SQLite => "SQLite local file state (no server sessions)".into(),
        DriverType::Mysql => "MySQL session monitoring is not enabled yet".into(),
        DriverType::SqlServer => "SQL Server session monitoring is not enabled yet".into(),
        DriverType::Oracle => "Oracle session monitoring is not enabled yet".into(),
        DriverType::MongoDb => "MongoDB session monitoring is not enabled yet".into(),
        DriverType::DuckDb => "DuckDB session monitoring is not enabled yet".into(),
    };

    Ok(MonitoringSnapshot {
        connection_id: connection_id.to_string(),
        driver: format!("{driver:?}"),
        sessions,
        locks,
        lock_error,
        relation_sizes,
        server,
        local,
        workload,
        fetched_at_ms: now_ms(),
        message,
    })
}
