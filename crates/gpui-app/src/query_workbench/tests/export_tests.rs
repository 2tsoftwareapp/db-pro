use super::*;

fn sample_result() -> UiQueryResult {
    UiQueryResult {
        columns: vec![
            UiColumn {
                name: "id".to_owned(),
                data_type: "integer".to_owned(),
                nullable: false,
            },
            UiColumn {
                name: "name".to_owned(),
                data_type: "text".to_owned(),
                nullable: true,
            },
            UiColumn {
                name: "active".to_owned(),
                data_type: "boolean".to_owned(),
                nullable: false,
            },
        ],
        rows: vec![
            vec![
                UiCell::Number("1".into()),
                UiCell::Text("Alice".into()),
                UiCell::Boolean(true),
            ],
            vec![UiCell::Number("2".into()), UiCell::Null, UiCell::Boolean(false)],
            vec![
                UiCell::Number("3".into()),
                UiCell::Text(String::new()),
                UiCell::Boolean(true),
            ],
        ],
        row_count: 3,
        duration_ms: 4,
    }
}

#[test]
fn export_query_result_supports_all_formats() {
    let result = sample_result();
    let target = ExportTarget {
        table_name: "users",
        schema_name: Some("public"),
        driver: "postgres",
        null_mode: ExportNullMode::PostgresSentinel,
    };

    let csv = String::from_utf8(export_query_result(&result, ExportFormat::Csv, target).expect("csv")).expect("utf8");
    assert!(csv.contains("id,name,active"));
    assert!(csv.contains("2,\\N,false"));

    let tsv = String::from_utf8(export_query_result(&result, ExportFormat::Tsv, target).expect("tsv")).expect("utf8");
    assert!(tsv.contains("id\tname\tactive"));
    assert!(tsv.contains("1\tAlice\ttrue"));

    let json =
        String::from_utf8(export_query_result(&result, ExportFormat::Json, target).expect("json")).expect("utf8");
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
    assert_eq!(parsed[0]["name"], "Alice");
    assert!(parsed[1]["name"].is_null());

    let xlsx = export_query_result(&result, ExportFormat::Excel, target).expect("xlsx");
    assert!(xlsx.starts_with(b"PK"));

    let md =
        String::from_utf8(export_query_result(&result, ExportFormat::Markdown, target).expect("md")).expect("utf8");
    assert!(md.contains("| id | name | active |"));
    assert!(md.contains("| 2 | NULL | false |"));

    let sql =
        String::from_utf8(export_query_result(&result, ExportFormat::SqlInsert, target).expect("sql")).expect("utf8");
    assert!(sql.contains("INSERT INTO \"public\".\"users\""));
    assert!(sql.contains("(2, NULL, FALSE)"));
}

#[test]
fn clipboard_formatters_distinguish_null_from_empty_string() {
    assert_eq!(format_copy_cell(&UiCell::Null), "\\N");
    assert_eq!(format_copy_cell(&UiCell::Text(String::new())), "");
    assert_eq!(format_copy_cell(&UiCell::Boolean(true)), "true");

    let row = vec![UiCell::Number("7".into()), UiCell::Null, UiCell::Text("ok".into())];
    assert_eq!(format_copy_row(3, &row), "7\t\\N\tok");

    let result = sample_result();
    let without_headers = format_copy_rows(&result.columns, &result.rows, false);
    assert!(without_headers.starts_with("1\tAlice\ttrue\n"));
    let with_headers = format_copy_rows(&result.columns, &result.rows, true);
    assert!(with_headers.starts_with("id\tname\tactive\n1\tAlice\ttrue\n"));
}

#[test]
fn delimited_preserves_legacy_csv_behavior() {
    let result = sample_result();
    let csv = delimited(&result, ',');
    assert_eq!(csv, "id,name,active\r\n1,Alice,true\r\n2,,false\r\n3,,true\r\n");
}

#[test]
fn visible_rows_snapshot_respects_sort_and_filter() {
    use std::rc::Rc;

    use super::super::results_view::QueryResultTable;
    use db_pro_protocol::{UiQueryExecutionOutput, UiStatementOutput};

    let result = UiQueryResult {
        columns: vec![
            UiColumn {
                name: "id".to_owned(),
                data_type: "integer".to_owned(),
                nullable: false,
            },
            UiColumn {
                name: "name".to_owned(),
                data_type: "text".to_owned(),
                nullable: false,
            },
        ],
        rows: vec![
            vec![UiCell::Number("1".into()), UiCell::Text("Alice".into())],
            vec![UiCell::Number("2".into()), UiCell::Text("Bob".into())],
            vec![UiCell::Number("3".into()), UiCell::Text("Alice Cooper".into())],
        ],
        row_count: 3,
        duration_ms: 2,
    };
    let output = Rc::new(UiQueryExecutionOutput {
        statements: vec![UiStatementOutput {
            statement_index: 0,
            result_set: Some(result),
            affected_rows: None,
            duration_ms: 2,
            message: None,
            error: None,
        }],
        total_duration_ms: 2,
    });

    let mut table = QueryResultTable::new(output, 0);
    table.set_sort(Some((0, true)));
    table.set_filter("alice");

    let (cols, visible_rows) = table.visible_rows_snapshot().expect("visible snapshot");
    assert_eq!(visible_rows.len(), 2);
    let tsv = format_copy_rows(&cols, &visible_rows, true);
    assert_eq!(tsv, "id\tname\n3\tAlice Cooper\n1\tAlice");
}
