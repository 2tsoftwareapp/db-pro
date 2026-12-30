use super::*;

fn sample_columns() -> [ExportColumn<'static>; 3] {
    [
        ExportColumn {
            name: "id",
            data_type: "int",
            nullable: false,
        },
        ExportColumn {
            name: "path",
            data_type: "text",
            nullable: true,
        },
        ExportColumn {
            name: "ok",
            data_type: "bool",
            nullable: true,
        },
    ]
}

fn render(columns: &[ExportColumn<'static>], rows: &[Vec<ExportCell<'static>>], settings: ExportSettings) -> String {
    String::from_utf8(write_rows(columns, rows, settings).expect("rows render")).expect("utf-8")
}

fn as_format(format: ExportFormat) -> ExportSettings {
    ExportSettings::new(format, "people", DriverType::Postgres)
}

fn insert_into(
    columns: &[ExportColumn<'static>],
    rows: &[Vec<ExportCell<'static>>],
    table: &str,
    driver: &str,
) -> String {
    let target = SqlInsertTarget {
        schema: "",
        table,
        driver,
    };
    format_result_sql_insert_qualified(columns, rows, target).expect("sql export")
}

fn sample_rows() -> Vec<Vec<ExportCell<'static>>> {
    vec![vec![
        ExportCell::Number("1"),
        ExportCell::Text("C:\\temp\\O'Brien"),
        ExportCell::Bool(true),
    ]]
}

#[test]
fn csv_export_preserves_null_sentinel_and_formula_guard() {
    let cols = [
        ExportColumn {
            name: "=evil",
            data_type: "text",
            nullable: false,
        },
        ExportColumn {
            name: "note",
            data_type: "text",
            nullable: true,
        },
    ];
    let rows = vec![vec![ExportCell::Number("-1+1"), ExportCell::Null]];
    let csv = render(&cols, &rows, as_format(ExportFormat::Csv));
    assert_eq!(csv, "'=evil,note\n'-1+1,\\N\n");

    let empty_null = render(
        &cols,
        &rows,
        ExportSettings {
            null_mode: ExportNullMode::EmptyString,
            ..as_format(ExportFormat::Csv)
        },
    );
    assert_eq!(empty_null, "'=evil,note\n'-1+1,\n");
}

#[test]
fn tsv_and_markdown_export_work() {
    let cols = sample_columns();
    let rows = vec![vec![
        ExportCell::Number("1"),
        ExportCell::Text("a|b\nc"),
        ExportCell::Null,
    ]];

    let tsv = render(&cols, &rows, as_format(ExportFormat::Tsv));
    assert_eq!(tsv, "id\tpath\tok\n1\t\"a|b\nc\"\t\\N\n");

    let md = render(&cols, &rows, as_format(ExportFormat::Markdown));
    assert_eq!(md, "| id | path | ok |\n| --- | --- | --- |\n| 1 | a\\|b c | NULL |\n");
}

#[test]
fn json_export_suffixes_duplicate_columns_and_preserves_large_integers() {
    let cols = [
        ExportColumn {
            name: "x",
            data_type: "int",
            nullable: false,
        },
        ExportColumn {
            name: "x",
            data_type: "bigint",
            nullable: false,
        },
    ];
    let rows = vec![vec![ExportCell::Number("42"), ExportCell::Number("9007199254740993")]];

    let json = render(&cols, &rows, as_format(ExportFormat::Json));
    assert!(json.contains("\"x\": 42"), "{json}");
    assert!(json.contains("\"x_2\": \"9007199254740993\""), "{json}");
}

#[test]
fn excel_preserves_inexact_numbers_as_original_text() {
    let mut actual = rust_xlsxwriter::Workbook::new();
    let mut expected = rust_xlsxwriter::Workbook::new();
    let properties = rust_xlsxwriter::DocProperties::new()
        .set_creation_datetime(&rust_xlsxwriter::ExcelDateTime::from_ymd(2026, 1, 1).unwrap());
    actual.set_properties(&properties);
    expected.set_properties(&properties);
    let sheet = actual.add_worksheet();
    let reference = expected.add_worksheet();
    for (row, value) in [
        "9007199254740993",
        "9007199254740993.00",
        "-9223372036854775809",
        "123456789012345678901234567890.1234",
        "0.123456789012345678901",
        "1.00000000000000001e12",
        "1e-400",
        "1e400",
    ]
    .into_iter()
    .enumerate()
    {
        write_excel_number(sheet, row as u32, 0, value).unwrap();
        reference.write_string(row as u32, 0, value).unwrap();
    }
    for (row, value) in ["42", "-1.25", "0.5000"].into_iter().enumerate() {
        write_excel_number(sheet, row as u32, 1, value).unwrap();
        reference
            .write_number(row as u32, 1, value.parse::<f64>().unwrap())
            .unwrap();
    }
    assert!(actual.save_to_buffer().unwrap() == expected.save_to_buffer().unwrap());
}

#[test]
fn excel_export_produces_valid_xlsx_archive() {
    let cols = sample_columns();
    let rows = sample_rows();
    let bytes = write_rows(&cols, &rows, as_format(ExportFormat::Excel)).expect("excel export");
    // XLSX files are ZIP archives starting with PK\x03\x04
    assert!(bytes.starts_with(b"PK\x03\x04"));
    assert!(bytes.len() > 200);
}

#[test]
fn sql_insert_uses_dialect_quoting_and_escaping() {
    let cols = sample_columns();
    let rows = sample_rows();

    let mysql = insert_into(&cols, &rows, "people", "mysql");
    assert!(mysql.contains("INSERT INTO `people` (`id`, `path`, `ok`)"), "{mysql}");
    assert!(mysql.contains("'C:\\\\temp\\\\O''Brien'"), "{mysql}");
    assert!(mysql.contains("TRUE"), "{mysql}");

    let mssql = insert_into(&cols, &rows, "people", "sql server");
    assert!(mssql.contains("INSERT INTO [people] ([id], [path], [ok])"), "{mssql}");
    assert!(mssql.contains("'C:\\temp\\O''Brien'"), "{mssql}");
    assert!(mssql.contains(", 1)"), "{mssql}");

    let pg = format_result_sql_insert_qualified(
        &cols,
        &rows,
        SqlInsertTarget {
            schema: "public",
            table: "people",
            driver: "postgres",
        },
    )
    .expect("sql export");
    assert!(
        pg.contains("INSERT INTO \"public\".\"people\" (\"id\", \"path\", \"ok\")"),
        "{pg}"
    );
}

#[test]
fn sql_insert_quotes_non_finite_numbers() {
    let cols = [ExportColumn {
        name: "val",
        data_type: "float",
        nullable: true,
    }];
    let rows = vec![vec![ExportCell::Number("NaN")], vec![ExportCell::Number("1.5")]];
    let sql = insert_into(&cols, &rows, "metrics", "postgres");
    assert!(sql.contains("('NaN'),"), "{sql}");
    assert!(sql.contains("(1.5);"), "{sql}");
}

#[test]
fn clipboard_escapes_literal_null_sentinels_only() {
    let cells = [
        ExportCell::Null,
        ExportCell::Text("NULL"),
        ExportCell::Text(r"\N"),
        ExportCell::Text(r"\\N"),
        ExportCell::Text(r"\Notes"),
    ];
    assert_eq!(format_clipboard_cell(&cells[2]), r"\\N");
    let column = ExportColumn {
        name: r"\N",
        data_type: "text",
        nullable: true,
    };
    assert_eq!(
        format_clipboard_rows_with_headers(&[column], &[&cells[..1]]),
        "\\\\N\n\\N"
    );
    assert_eq!(
        format_clipboard_row(cells.len(), &cells),
        "\\N\tNULL\t\\\\N\t\\\\\\N\t\\Notes"
    );
}

#[test]
fn clipboard_helpers_preserve_empty_string_and_null_sentinel() {
    assert_eq!(format_clipboard_cell(&ExportCell::Null), "\\N");
    assert_eq!(format_clipboard_cell(&ExportCell::Text("")), "");
    assert_eq!(format_clipboard_row(1, &[ExportCell::Text("")]), "\"\"");
    assert_eq!(format_clipboard_cell(&ExportCell::Text("hello")), "hello");

    let cols = [
        ExportColumn {
            name: "a",
            data_type: "text",
            nullable: true,
        },
        ExportColumn {
            name: "b",
            data_type: "text",
            nullable: true,
        },
    ];
    let rows = vec![
        vec![ExportCell::Null, ExportCell::Text("")],
        vec![ExportCell::Text("=1+1"), ExportCell::Text("+84 912 345 678")],
    ];

    assert_eq!(format_clipboard_row(2, &rows[0]), "\\N\t");
    assert_eq!(
        format_clipboard_rows_with_headers(&cols, &rows),
        "a\tb\n\\N\t\n'=1+1\t+84 912 345 678"
    );
    assert_eq!(
        format_clipboard_csv_rows(&cols, &rows),
        "a,b\n\\N,\n=1+1,+84 912 345 678"
    );
}

#[test]
fn export_result_dispatches_all_formats() {
    let cols = sample_columns();
    let rows = sample_rows();
    for format in ExportFormat::ALL {
        let opts = ExportOptions::new(format, "people", "postgres");
        let bytes = export_result(&cols, &rows, &opts).expect("export format");
        assert!(!bytes.is_empty(), "empty bytes for {format:?}");
    }
}

#[test]
fn sql_bytes_use_the_binary_literal_of_each_driver() {
    let cell = ExportCell::Bytes("\\x00ff");
    assert_eq!(format_cell_sql_literal(&cell, DriverType::Postgres), "'\\x00ff'");
    assert_eq!(format_cell_sql_literal(&cell, DriverType::SQLite), "X'00ff'");
    assert_eq!(format_cell_sql_literal(&cell, DriverType::Mysql), "X'00ff'");
    assert_eq!(format_cell_sql_literal(&cell, DriverType::SqlServer), "0x00ff");
    assert_eq!(format_cell_sql_literal(&cell, DriverType::Oracle), "HEXTORAW('00ff')");
}

#[test]
fn text_that_only_looks_like_bytes_stays_quoted() {
    let cell = ExportCell::Bytes("\\x00'); DROP TABLE t; --");
    assert_eq!(
        format_cell_sql_literal(&cell, DriverType::SQLite),
        "'\\x00''); DROP TABLE t; --'"
    );
}
