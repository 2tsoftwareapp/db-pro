use super::*;
use crate::application::result_export::write_rows;

const COLUMNS: [ExportColumn<'static>; 2] = [
    ExportColumn {
        name: "id",
        data_type: "int",
        nullable: false,
    },
    ExportColumn {
        name: "note",
        data_type: "text",
        nullable: true,
    },
];

fn render(rows: &[Vec<ExportCell<'static>>], settings: ExportSettings) -> String {
    String::from_utf8(write_rows(&COLUMNS, rows, settings).expect("rows render")).expect("utf-8")
}

fn settings(format: ExportFormat) -> ExportSettings {
    ExportSettings::new(format, "notes", DriverType::Postgres)
}

#[test]
fn a_value_holding_the_chosen_delimiter_is_quoted() {
    let rows = [vec![ExportCell::Number("1"), ExportCell::Text("a;b,c")]];
    let semicolon = ExportSettings {
        delimiter: ExportDelimiter::Semicolon,
        ..settings(ExportFormat::Csv)
    };
    assert_eq!(render(&rows, semicolon), "id;note\n1;\"a;b,c\"\n");
    let tab = ExportSettings {
        delimiter: ExportDelimiter::Tab,
        ..settings(ExportFormat::Csv)
    };
    assert_eq!(tab.extension(), "tsv");
    assert_eq!(render(&rows, tab), "id\tnote\n1\ta;b,c\n");
}

#[test]
fn header_null_text_and_formula_guard_follow_the_settings() {
    let rows = [
        vec![ExportCell::Number("1"), ExportCell::Null],
        vec![ExportCell::Number("2"), ExportCell::Text("=1+1")],
    ];
    let plain = ExportSettings {
        header: false,
        null_mode: ExportNullMode::EmptyString,
        safety: DelimitedSafety::Raw,
        ..settings(ExportFormat::Csv)
    };
    assert_eq!(render(&rows, plain), "1,\n2,=1+1\n");
    assert_eq!(render(&rows, settings(ExportFormat::Csv)), "id,note\n1,\\N\n2,'=1+1\n");
}

#[test]
fn streamed_json_matches_the_pretty_printed_array() {
    let rows = [
        vec![ExportCell::Number("1"), ExportCell::Text("two\nlines")],
        vec![ExportCell::Number("2"), ExportCell::Json(r#"{"a":[1]}"#)],
    ];
    let text = render(&rows, settings(ExportFormat::Json));
    let value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
    assert_eq!(
        value,
        serde_json::json!([{"id": 1, "note": "two\nlines"}, {"id": 2, "note": {"a": [1]}}])
    );
    assert_eq!(text, serde_json::to_string_pretty(&value).expect("pretty"));
    assert_eq!(render(&[], settings(ExportFormat::Json)), "[]");
}

#[test]
fn sql_insert_starts_a_new_statement_every_fifty_rows() {
    let rows = vec![vec![ExportCell::Number("1"), ExportCell::Null]; 51];
    let sql = render(&rows, settings(ExportFormat::SqlInsert));
    assert_eq!(sql.matches("INSERT INTO \"notes\"").count(), 2);
    assert_eq!(sql.matches(";\n\n").count(), 2);
    assert!(sql.ends_with("VALUES\n  (1, NULL);\n\n"), "{sql}");
    assert_eq!(render(&[], settings(ExportFormat::SqlInsert)), "");
}

#[test]
fn copy_names_the_schema_and_ends_the_data() {
    let qualified = ExportSettings {
        schema: "app".into(),
        ..settings(ExportFormat::SqlCopy)
    };
    let rows = [vec![ExportCell::Number("1"), ExportCell::Text("a\tb")]];
    assert_eq!(
        render(&rows, qualified),
        "COPY \"app\".\"notes\" (\"id\", \"note\") FROM stdin;\n1\ta\\tb\n\\.\n"
    );
}

#[test]
fn excel_refuses_a_row_the_sheet_cannot_hold() {
    let mut writer = ResultWriter::begin(Vec::new(), &COLUMNS, settings(ExportFormat::Excel)).expect("sheet opens");
    writer.rows = EXCEL_MAX_ROWS;
    let error = writer
        .row(&[ExportCell::Number("1"), ExportCell::Null])
        .expect_err("the sheet is full");
    assert!(matches!(error, DbError::Validation(message) if message.contains("Excel")));
}

#[test]
fn database_values_keep_their_full_text() {
    let long = CellValue::Text("x".repeat(100_000));
    assert!(matches!(ExportValue::from(&long).as_cell(), ExportCell::Text(text) if text.len() == 100_000));
    let bytes = CellValue::Bytes(vec![0, 255]);
    assert_eq!(ExportValue::from(&bytes).as_cell(), ExportCell::Bytes("\\x00ff"));
}

#[test]
fn non_finite_floats_export_as_quoted_text_not_a_bare_json_or_sql_number() {
    use crate::application::result_export::{cell_to_json_value, format_cell_sql_literal};

    for float in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let cell_value = CellValue::Float64(float);
        let value = ExportValue::from(&cell_value);
        let cell = value.as_cell();
        // Neither token is a valid bare JSON number; both must come back as a string.
        assert_eq!(cell_to_json_value(&cell), serde_json::Value::String(float.to_string()));
        // A bare NaN/inf token is not a valid SQL numeric literal either; quoting it lets the
        // destination column's own cast (e.g. Postgres `'NaN'::float8`) parse it back.
        assert_eq!(
            format_cell_sql_literal(&cell, DriverType::Postgres),
            format!("'{float}'")
        );
    }
}

#[test]
fn ndjson_writes_one_compact_object_per_line_and_nothing_else() {
    let rows = [
        vec![ExportCell::Number("1"), ExportCell::Null],
        vec![ExportCell::Number("2"), ExportCell::Text("hi")],
    ];
    let text = render(&rows, settings(ExportFormat::Ndjson));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], r#"{"id":1,"note":null}"#);
    assert_eq!(lines[1], r#"{"id":2,"note":"hi"}"#);
    assert_eq!(ExportFormat::Ndjson.extension(), "ndjson");
}

#[test]
fn ndjson_of_zero_rows_is_an_empty_file() {
    let rows: [Vec<ExportCell<'static>>; 0] = [];
    assert_eq!(render(&rows, settings(ExportFormat::Ndjson)), "");
}
