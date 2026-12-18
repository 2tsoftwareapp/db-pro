use super::*;
use db_pro_core::domain::{
    change_journal::{Operation, RowImage},
    query::QueryParam,
};

#[test]
fn retention_is_bounded_by_connection_age_and_count() {
    let path = std::env::temp_dir().join(format!("db-pro-journal-{}.sqlite", Uuid::new_v4()));
    let store = JournalStore {
        path: path.clone(),
        id: ConnectionId::new(),
        policy: JournalPolicy {
            max_entries: 2,
            max_days: 1,
            ..Default::default()
        },
    };
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(crate::meta::schema::SCHEMA).unwrap();
    let entry = |age| ChangeJournalEntry {
        id: Uuid::new_v4(),
        connection_id: store.id,
        schema: "main".into(),
        table_name: "orders".into(),
        operation: Operation::Insert,
        primary_key_json: RowImage::from([("id".into(), QueryParam::Int64(1))]),
        before_image_json: None,
        after_image_json: Some(RowImage::new()),
        executed_sql: "INSERT".into(),
        timestamp_utc: Utc::now() - chrono::Duration::days(age),
        transaction_id: Uuid::new_v4(),
        undone_at: None,
    };
    store.append(&[entry(2)]).unwrap();
    assert!(store.entries(None).unwrap().is_empty());
    let latest = entry(0);
    store.append(&[entry(0), entry(0), latest.clone()]).unwrap();
    let entries = store.entries(None).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0], latest);
    let other = JournalStore {
        id: ConnectionId::new(),
        ..store
    };
    assert!(other.entry(latest.id).is_err());
    drop(conn);
    std::fs::remove_file(path).unwrap();
}
