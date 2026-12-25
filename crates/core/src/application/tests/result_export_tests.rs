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
fn clipboard_helpers_preserve_empty_string_and_null_sentinel() {
    assert_eq!(format_clipboard_cell(&ExportCell::Null), "\\N");
    assert_eq!(format_clipboard_cell(&ExportCell::Text("")), "");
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
