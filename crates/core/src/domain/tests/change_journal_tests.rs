use super::*;
use crate::domain::connection::{ConnectionConfig, ConnectionEnvironment};

#[test]
fn missing_environment_is_local_and_old_labels_still_load() {
    let mut config = serde_json::to_value(ConnectionConfig::default()).unwrap();
    config.as_object_mut().unwrap().remove("environment");
    assert_eq!(
        serde_json::from_value::<ConnectionConfig>(config).unwrap().environment,
        ConnectionEnvironment::Local
    );
    assert_eq!(
        serde_json::from_str::<ConnectionEnvironment>(r#""development""#).unwrap(),
        ConnectionEnvironment::Local
    );
}

#[test]
fn export_round_trips_images_and_quotes_fields() {
    let entry = ChangeJournalEntry {
        id: Uuid::new_v4(),
        connection_id: ConnectionId::new(),
        schema: "main".into(),
        table_name: "a,\"b".into(),
        primary_key_json: RowImage::from([("id".into(), QueryParam::Int64(i64::MAX))]),
        operation: Operation::Delete,
        before_image_json: Some(RowImage::from([("txt".into(), QueryParam::Text("a,\nb".into()))])),
        after_image_json: None,
        executed_sql: "DELETE FROM t WHERE id=?".into(),
        timestamp_utc: Utc::now(),
        transaction_id: Uuid::new_v4(),
        undone_at: None,
    };
    let entries = vec![entry];
    let json = export(&entries, AuditFormat::Json).unwrap();
    assert_eq!(serde_json::from_str::<Vec<ChangeJournalEntry>>(&json).unwrap(), entries);
    let csv = export(&entries, AuditFormat::Csv).unwrap();
    let record = csv::Reader::from_reader(csv.as_bytes())
        .records()
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(&record[3], "a,\"b");
    assert_eq!(
        serde_json::from_str::<RowImage>(&record[6]).unwrap(),
        entries[0].before_image_json.clone().unwrap()
    );
}

#[test]
fn journal_excludes_masked_tables_and_sensitive_columns() {
    use crate::domain::masking::{ColumnMask, MaskRule};
    let mut policy =
        JournalPolicy::from_tags(&["journal:exclude-masked".into(), "journal:exclude=private".into()]).unwrap();
    policy.exclude_masked(&MaskingProfile {
        table: "orders".into(),
        columns: vec![ColumnMask {
            column: "key".into(),
            rule: MaskRule::Redact,
            replacement: String::new(),
            keep_prefix: 0,
            keep_suffix: 0,
        }],
        ..Default::default()
    });
    assert!(!policy.captures("main", "Orders"));
    assert!(!policy.captures("main", "private"));
    assert!(!policy.captures_columns(&["password".into()]));
    assert!(policy.captures("main", "inventory"));
}
