//! Tests for `../query_history_repo.rs` (moved out of the source file).
use super::parse_metric;

#[test]
fn query_history_metrics_reject_invalid_values() {
    assert_eq!(parse_metric("42", "row_count").unwrap(), 42);
    for value in ["", "-1", "1.5"] {
        assert!(parse_metric(value, "row_count").is_err(), "value {value:?} should fail");
    }
}

/// #600: a failed statement is stored with `success = 0` and its error text, and
/// the migration adds the columns to an existing (v2-shaped) table.
#[tokio::test]
async fn failed_statements_round_trip_through_history_600() {
    use crate::meta::migration::migrate;
    use crate::meta::schema::SCHEMA;
    use crate::sqlite::actor::SqliteActor;
    use db_pro_core::domain::connection::ConnectionId;
    use db_pro_core::domain::query::QueryResult;
    use db_pro_core::ports::{NewQueryHistory, QueryHistoryRepository};

    let handle = SqliteActor::spawn(":memory:").unwrap();
    handle.execute_statement(SCHEMA.into()).await.unwrap();
    migrate(&handle).await.unwrap();
    let store = super::SQLiteMetaStore::from_handle(handle);

    let connection_id = ConnectionId::new();
    let failed = QueryResult {
        columns: Vec::new(),
        rows: Vec::new(),
        row_count: 0,
        duration_ms: 12,
    };
    store
        .save(NewQueryHistory {
            connection_id: &connection_id,
            sql: "SELECT * FROM nope",
            result: Some(&failed),
            status: db_pro_core::domain::history::QueryHistoryStatus::Failed,
            database: None,
            schema: None,
            error_message: Some("relation \"nope\" does not exist".to_owned()),
            sqlstate: None,
            source: None,
        })
        .await
        .unwrap();

    let entries = store.list(&connection_id, 10).await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(
        entries[0].status,
        db_pro_core::domain::history::QueryHistoryStatus::Failed
    );
    assert_eq!(
        entries[0].error_message.as_deref(),
        Some("relation \"nope\" does not exist")
    );
    assert_eq!(entries[0].duration_ms, 12);
}

async fn saved_store() -> super::SQLiteMetaStore {
    let handle = crate::sqlite::actor::SqliteActor::spawn(":memory:").unwrap();
    handle
        .execute_statement(crate::meta::schema::SCHEMA.into())
        .await
        .unwrap();
    crate::meta::migration::migrate(&handle).await.unwrap();
    super::SQLiteMetaStore::from_handle(handle)
}

#[tokio::test]
async fn history_lists_only_what_the_user_ran_and_keeps_unlabelled_entries() {
    use super::*;

    let store = saved_store().await;
    let connection_id = ConnectionId::new();
    let sources = QuerySource::ALL.into_iter().map(Some).chain([None]);
    for source in sources {
        let sql = source.map_or("unlabelled", QuerySource::as_str);
        store
            .save(NewQueryHistory {
                connection_id: &connection_id,
                sql,
                result: None,
                status: QueryHistoryStatus::Failed,
                database: None,
                schema: None,
                error_message: None,
                sqlstate: Some("42P01".to_owned()),
                source,
            })
            .await
            .unwrap();
    }

    let entries = store.list(&connection_id, 10).await.unwrap();
    let mut listed: Vec<_> = entries.iter().map(|entry| (entry.sql.as_str(), entry.source)).collect();
    listed.sort_by_key(|(sql, _)| *sql);
    assert_eq!(
        listed,
        [
            ("data_tools", Some(QuerySource::DataTools)),
            ("editor", Some(QuerySource::Editor)),
            ("saved_task", Some(QuerySource::SavedTask)),
            ("unlabelled", None),
        ]
    );
    assert!(entries.iter().all(|entry| entry.sqlstate.as_deref() == Some("42P01")));
    // The limit counts listed entries, not the hidden ones saved after them.
    assert_eq!(store.list(&connection_id, 4).await.unwrap().len(), 4);
}

#[test]
fn an_entry_is_dated_by_its_start() {
    let ended = chrono::DateTime::from_timestamp(1_000, 0).unwrap();
    assert_eq!(super::started_at(ended, 400_000).timestamp(), 600);
    assert_eq!(super::started_at(ended, u64::MAX), ended);
}

#[tokio::test]
async fn list_returns_only_user_runs_and_applies_the_limit_after_filtering() {
    use crate::meta::migration::migrate;
    use crate::meta::schema::SCHEMA;
    use crate::sqlite::actor::SqliteActor;
    use db_pro_core::domain::connection::ConnectionId;
    use db_pro_core::domain::history::{QueryHistoryStatus, QuerySource};
    use db_pro_core::ports::{NewQueryHistory, QueryHistoryRepository};

    let handle = SqliteActor::spawn(":memory:").unwrap();
    handle.execute_statement(SCHEMA.into()).await.unwrap();
    migrate(&handle).await.unwrap();
    let store = super::SQLiteMetaStore::from_handle(handle);
    let connection_id = ConnectionId::new();

    let sources: Vec<Option<QuerySource>> = std::iter::once(None)
        .chain(QuerySource::ALL.into_iter().map(Some))
        .collect();
    for source in &sources {
        store
            .save(NewQueryHistory {
                connection_id: &connection_id,
                sql: source.map_or("unknown", QuerySource::as_str),
                result: None,
                status: QueryHistoryStatus::Success,
                database: None,
                schema: None,
                error_message: None,
                sqlstate: None,
                source: *source,
            })
            .await
            .unwrap();
    }

    let mut expected: Vec<&str> = sources
        .iter()
        .filter(|source| source.is_none_or(QuerySource::is_user_run))
        .map(|source| source.map_or("unknown", QuerySource::as_str))
        .collect();
    expected.sort_unstable();
    assert!(expected.len() < sources.len(), "some source must be hidden");

    let limit = u32::try_from(expected.len()).unwrap();
    let entries = store.list(&connection_id, limit).await.unwrap();
    let mut listed: Vec<&str> = entries.iter().map(|entry| entry.sql.as_str()).collect();
    listed.sort_unstable();
    assert_eq!(listed, expected);
}
