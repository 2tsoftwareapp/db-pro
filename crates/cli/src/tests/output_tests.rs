use super::*;

#[test]
fn null_displays_as_empty_text_but_as_json_null() {
    assert_eq!(cell_display(&CellValue::Null), "");
    assert_eq!(cell_to_json(&CellValue::Null), serde_json::Value::Null);
}

#[test]
fn numbers_round_trip_through_json_as_numbers_not_strings() {
    assert_eq!(cell_to_json(&CellValue::Int64(42)), serde_json::json!(42));
    assert_eq!(cell_to_json(&CellValue::Float64(1.5)), serde_json::json!(1.5));
}

#[test]
fn bytes_display_as_a_hex_literal_in_both_text_and_json() {
    let cell = CellValue::Bytes(vec![0xDE, 0xAD]);
    assert_eq!(cell_display(&cell), "\\xdead");
    assert_eq!(cell_to_json(&cell), serde_json::Value::String("\\xdead".to_owned()));
}

#[test]
fn json_cells_keep_their_native_shape_in_json_output() {
    let cell = CellValue::Json(serde_json::json!({"a": 1}));
    assert_eq!(cell_to_json(&cell), serde_json::json!({"a": 1}));
    assert_eq!(cell_display(&cell), "{\"a\":1}");
}

#[test]
fn text_like_variants_display_their_inner_string_verbatim() {
    assert_eq!(cell_display(&CellValue::Text("hello".into())), "hello");
    assert_eq!(cell_display(&CellValue::Uuid("u-1".into())), "u-1");
}

fn result(columns: &[&str], rows: Vec<Vec<CellValue>>) -> QueryResult {
    QueryResult {
        columns: columns
            .iter()
            .map(|name| db_pro_core::domain::query::ColumnMeta {
                name: (*name).to_owned(),
                data_type: "text".to_owned(),
                nullable: true,
            })
            .collect(),
        row_count: rows.len() as u64,
        rows: rows.into_iter().map(db_pro_core::domain::query::Row).collect(),
        duration_ms: 0,
    }
}

fn rendered(result: &QueryResult, format: OutputFormat) -> String {
    let mut out = Vec::new();
    render_query_result(&mut out, result, format).expect("render");
    String::from_utf8(out).expect("utf-8")
}

fn text(value: &str) -> CellValue {
    CellValue::Text(value.to_owned())
}

#[test]
fn table_columns_align_by_display_width() {
    let result = result(
        &["a", "b"],
        vec![vec![text("é"), text("1")], vec![text("日本"), text("2")]],
    );
    assert_eq!(
        rendered(&result, OutputFormat::Table),
        "a     b\n----  -\né     1\n日本  2\n(2 rows)\n"
    );
}

#[test]
fn a_statement_without_columns_prints_only_the_row_count() {
    let result = result(&[], Vec::new());
    assert_eq!(rendered(&result, OutputFormat::Table), "(0 rows)\n");
}

#[test]
fn csv_and_json_render_multi_byte_values() {
    let result = result(&["name"], vec![vec![text("日本")]]);
    assert_eq!(rendered(&result, OutputFormat::Csv), "name\n日本\n");
    assert!(rendered(&result, OutputFormat::Json).contains("\"name\": \"日本\""));
}

#[test]
fn a_closed_pipe_keeps_its_error_kind_through_csv() {
    struct ClosedPipe;
    impl std::io::Write for ClosedPipe {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let big = "x".repeat(64 * 1024);
    let result = result(&["name"], vec![vec![text(&big)]]);
    for format in [OutputFormat::Csv, OutputFormat::Table, OutputFormat::Json] {
        let error = render_query_result(&mut ClosedPipe, &result, format).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::BrokenPipe, "{format:?}");
    }
}

#[test]
fn a_table_cell_with_line_breaks_stays_on_one_row() {
    use db_pro_core::domain::query::{ColumnMeta, Row};

    let result = QueryResult {
        columns: vec![ColumnMeta {
            name: "note".to_owned(),
            data_type: "text".to_owned(),
            nullable: true,
        }],
        rows: vec![Row(vec![CellValue::Text("a\nb\tc".to_owned())])],
        row_count: 1,
        duration_ms: 0,
    };
    let mut out = Vec::new();
    render_query_result(&mut out, &result, OutputFormat::Table).expect("render");

    let text = String::from_utf8(out).expect("utf8");
    assert!(text.contains("a\\nb\\tc"), "{text}");
    assert_eq!(text.lines().count(), 4, "{text}");
}

#[test]
fn a_literal_backslash_sequence_reads_differently_from_a_line_break() {
    assert_eq!(one_line("a\\nb"), "a\\\\nb");
    assert_eq!(one_line("a\nb"), "a\\nb");
}
