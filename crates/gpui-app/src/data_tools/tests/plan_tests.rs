use super::*;
use db_pro_protocol::{UiCell, UiColumn, UiQueryResult};

#[test]
fn parse_csv_basic_rows() {
    let rows = parse_csv("a,b\n1,2\n").expect("parses");
    assert_eq!(
        rows,
        vec![
            vec!["a".to_owned(), "b".to_owned()],
            vec!["1".to_owned(), "2".to_owned()]
        ]
    );
}

#[test]
fn parse_csv_quoted_fields_with_commas_and_escapes() {
    let rows = parse_csv("\"a,b\",\"he said \"\"hi\"\"\"\n").expect("parses");
    assert_eq!(rows, vec![vec!["a,b".to_owned(), "he said \"hi\"".to_owned()]]);
}

#[test]
fn parse_csv_crlf_endings() {
    let rows = parse_csv("a,b\r\n1,2\r\n").expect("parses");
    assert_eq!(rows.len(), 2);
}

#[test]
fn parse_csv_unterminated_quote_fails() {
    assert!(parse_csv("\"open").is_err());
}

#[test]
fn parse_csv_single_empty_quoted_field() {
    let rows = parse_csv("\"\"").expect("parses");
    assert_eq!(rows, vec![vec![String::new()]]);
}

#[test]
fn import_sql_quotes_identifiers_and_literals() {
    let columns = vec!["id".to_owned(), "name".to_owned()];
    let rows = vec![vec!["1".to_owned(), "o'brien".to_owned()]];
    let sql = build_import_insert_sql("public", "users", &columns, &rows).expect("builds");
    assert!(sql.contains("INSERT INTO \"public\".\"users\" (\"id\", \"name\") VALUES ('1', 'o''brien');"));
    // The runtime wraps a mutating batch itself and refuses explicit transaction control.
    assert!(!sql.contains("BEGIN;"));
    assert!(!sql.contains("COMMIT;"));
}

#[test]
fn import_sql_null_token_stays_unquoted() {
    let columns = vec!["id".to_owned()];
    let rows = vec![vec!["NULL".to_owned()]];
    let sql = build_import_insert_sql("", "t", &columns, &rows).expect("builds");
    assert!(sql.contains("VALUES (NULL);"));
}

#[test]
fn import_sql_rejects_width_mismatch() {
    let columns = vec!["a".to_owned(), "b".to_owned()];
    let rows = vec![vec!["1".to_owned()]];
    assert!(build_import_insert_sql("", "t", &columns, &rows).is_err());
}

#[test]
fn csv_render_quotes_fields_with_commas() {
    let result = UiQueryResult {
        columns: vec![UiColumn {
            name: "name".to_owned(),
            data_type: "text".to_owned(),
            nullable: true,
        }],
        rows: vec![vec![UiCell::Text("a,b".to_owned())]],
        row_count: 1,
        duration_ms: 1,
    };
    let (text, truncated) = render_export(&result, true);
    assert!(!truncated);
    assert!(text.contains("\"a,b\""));
}

#[test]
fn jsonl_render_escapes_strings() {
    let result = UiQueryResult {
        columns: vec![
            UiColumn {
                name: "n".to_owned(),
                data_type: "int".to_owned(),
                nullable: true,
            },
            UiColumn {
                name: "t".to_owned(),
                data_type: "text".to_owned(),
                nullable: true,
            },
        ],
        rows: vec![vec![UiCell::Number("42".to_owned()), UiCell::Text("a\"b".to_owned())]],
        row_count: 1,
        duration_ms: 1,
    };
    let (text, _) = render_export(&result, false);
    assert_eq!(text, "{\"n\":42,\"t\":\"a\\\"b\"}\n");
}

#[test]
fn jsonl_render_null_and_boolean() {
    let result = UiQueryResult {
        columns: vec![
            UiColumn {
                name: "a".to_owned(),
                data_type: "int".to_owned(),
                nullable: true,
            },
            UiColumn {
                name: "b".to_owned(),
                data_type: "bool".to_owned(),
                nullable: true,
            },
        ],
        rows: vec![vec![UiCell::Null, UiCell::Boolean(true)]],
        row_count: 1,
        duration_ms: 1,
    };
    let (text, _) = render_export(&result, false);
    assert_eq!(text, "{\"a\":null,\"b\":true}\n");
}

#[test]
fn csv_export_does_not_emit_spreadsheet_formulas() {
    assert_eq!(csv_field("=1+1"), "'=1+1");
    assert_eq!(csv_field("-42"), "-42");
}

#[test]
fn synthetic_sql_carries_no_transaction_control() {
    let plan = db_pro_core::domain::synthetic_data::SyntheticPlan {
        schema: "main".to_owned(),
        table: "t".to_owned(),
        columns: vec![db_pro_core::domain::synthetic_data::ColumnSpec {
            name: "id".to_owned(),
            data_type: "integer".to_owned(),
            nullable: false,
            is_primary_key: true,
            generator: db_pro_core::domain::synthetic_data::infer_generator("integer"),
            fk_values: Vec::new(),
        }],
        row_count: 2,
        seed: 1,
        null_rate_pct: 0,
    };
    let (sql, rows) = build_synthetic_insert_sql(&plan).expect("builds");
    assert_eq!(rows, 2);
    assert_eq!(sql.matches("INSERT INTO").count(), 2);
    assert!(!sql.contains("BEGIN;"));
    assert!(!sql.contains("COMMIT;"));
}
