use super::*;
use db_pro_protocol::UiColumn;

fn result() -> UiQueryResult {
    let column = |name: &str| UiColumn {
        name: name.to_owned(),
        data_type: "text".to_owned(),
        nullable: true,
    };
    UiQueryResult {
        columns: vec![column("id"), column("Email")],
        rows: vec![
            vec![
                UiCell::Number("1".to_owned()),
                UiCell::Text("an@example.com".to_owned()),
            ],
            vec![UiCell::Number("2".to_owned()), UiCell::Null],
        ],
        row_count: 2,
        duration_ms: 1,
    }
}

#[test]
fn detected_columns_are_masked_and_null_stays_null() {
    let mut value = result();
    let masked = apply_mask(&mut value, "", MaskChoice::Redact, "k").expect("masks");
    assert_eq!(masked, vec!["Email".to_owned()]);
    assert_eq!(value.rows[0][1], UiCell::Text("***".to_owned()));
    assert_eq!(value.rows[1][1], UiCell::Null);
    assert_eq!(value.rows[0][0], UiCell::Number("1".to_owned()));
}

#[test]
fn a_misspelled_column_refuses_the_export() {
    let mut value = result();
    assert!(apply_mask(&mut value, "emial", MaskChoice::Redact, "k").is_err());
}

#[test]
fn key_is_created_once_and_reused() {
    let dir = std::env::temp_dir().join(format!("dbpro-mask-{}", uuid::Uuid::new_v4()));
    let first = key_material(&dir);
    let second = key_material(&dir);
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(first.expect("creates"), second.expect("reads"));
}
