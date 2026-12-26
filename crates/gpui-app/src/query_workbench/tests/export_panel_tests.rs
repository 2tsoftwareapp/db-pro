use std::rc::Rc;

use db_pro_core::application::result_export::write_rows;
use db_pro_protocol::{UiColumn, UiQueryExecutionOutput, UiQueryResult, UiStatementOutput};

use super::super::results_view::QueryResultTable;
use super::*;

fn column(name: &str, data_type: &str) -> UiColumn {
    UiColumn {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        nullable: true,
    }
}

fn sample() -> UiQueryResult {
    let row = |id: &str, name: UiCell| vec![UiCell::Number(id.to_owned()), name, UiCell::Boolean(true)];
    let rows = vec![
        row("1", UiCell::Text("Alice".into())),
        row("2", UiCell::Null),
        row("3", UiCell::Text("=1+1".into())),
        row("4", UiCell::Text("Bob".into())),
    ];
    UiQueryResult {
        columns: vec![column("id", "int8"), column("name", "text"), column("active", "bool")],
        row_count: rows.len() as u64,
        rows,
        duration_ms: 1,
    }
}

fn table(result: UiQueryResult) -> QueryResultTable {
    let statement = UiStatementOutput {
        statement_index: 0,
        result_set: Some(result),
        affected_rows: None,
        duration_ms: 1,
        message: None,
        error: None,
    };
    QueryResultTable::new(
        Rc::new(UiQueryExecutionOutput {
            statements: vec![statement],
            total_duration_ms: 1,
        }),
        0,
    )
}

fn settings(format: ExportFormat) -> ExportSettings {
    ExportSettings {
        schema: "public".to_owned(),
        ..ExportSettings::new(format, "users", DriverType::Postgres)
    }
}

fn preview(format: ExportFormat) -> Option<String> {
    let table = table(sample());
    let rows = table.export_rows(None, Err("")).expect("rows");
    preview_text(&rows, ExportScope::Loaded, &settings(format))
}

fn whole_file(format: ExportFormat) -> String {
    let result = sample();
    let columns = ui_columns_to_export_columns(&result.columns);
    let bytes = write_rows(&columns, &ui_rows_to_export_rows(&result.rows), settings(format)).expect("export");
    String::from_utf8(bytes).expect("text")
}

#[test]
fn the_preview_is_the_start_of_the_file() {
    for format in panel_formats(DriverType::Postgres) {
        let Some(preview) = preview(format) else {
            assert!(
                matches!(format, ExportFormat::Excel | ExportFormat::Parquet),
                "{format:?}"
            );
            continue;
        };
        let file = whole_file(format);
        let expected: Vec<&str> = file.lines().take(preview_lines(format)).collect();
        assert_eq!(preview.lines().collect::<Vec<_>>(), expected, "{format:?}");
    }
}

#[test]
fn a_csv_preview_follows_the_options() {
    let table = table(sample());
    let rows = table.export_rows(None, Err("")).expect("rows");
    let options = ExportSettings {
        delimiter: ExportDelimiter::Semicolon,
        header: false,
        null_mode: ExportNullMode::EmptyString,
        ..settings(ExportFormat::Csv)
    };
    let text = preview_text(&rows, ExportScope::Loaded, &options).expect("text");
    assert_eq!(text, "1;Alice;true\n2;;true\n3;'=1+1;true");
}

#[test]
fn long_values_are_cut_in_the_preview_only() {
    let mut result = sample();
    result.rows[0][1] = UiCell::Text("x".repeat(5_000));
    let table = table(result);
    let rows = table.export_rows(None, Err("")).expect("rows");
    let text = preview_text(&rows, ExportScope::Loaded, &settings(ExportFormat::Csv)).expect("text");
    assert!(text.lines().all(|line| line.chars().count() <= MAX_PREVIEW_CHARS + 1));
    assert!(text.contains('…'));
}

#[test]
fn copy_is_offered_for_postgres_only_and_tsv_is_a_delimiter() {
    assert!(panel_formats(DriverType::Postgres).contains(&ExportFormat::SqlCopy));
    assert!(!panel_formats(DriverType::SQLite).contains(&ExportFormat::SqlCopy));
    assert!(!panel_formats(DriverType::SQLite).contains(&ExportFormat::Tsv));
    assert_eq!(split_tsv(ExportFormat::Tsv), (ExportFormat::Csv, ExportDelimiter::Tab));
}

#[test]
fn the_first_scope_fits_what_was_opened() {
    let query = ExportOrigin::Query("query-1".to_owned());
    let open_table = ExportOrigin::Table(("public".to_owned(), "users".to_owned()));
    let mut table = table(sample());
    let scope = |table: &QueryResultTable, origin: &ExportOrigin, total: u64| {
        initial_scope(origin, &table.export_rows(Some(total), Err("")).expect("rows"))
    };
    assert_eq!(scope(&table, &query, 100), ExportScope::Loaded);
    assert_eq!(scope(&table, &open_table, 100), ExportScope::Complete);
    assert_eq!(scope(&table, &open_table, 4), ExportScope::Loaded);
    table.click_row(1, super::super::row_selection::RowClick::Replace);
    assert_eq!(scope(&table, &query, 4), ExportScope::Selected);
    // In a table one row is only where the cursor is.
    assert_eq!(scope(&table, &open_table, 4), ExportScope::Loaded);
    table.set_filter("bob");
    assert_eq!(scope(&table, &query, 4), ExportScope::Matching);
}

#[test]
fn picked_rows_follow_the_sort_and_do_not_survive_a_filter() {
    use super::super::row_selection::RowClick;

    let mut table = table(sample());
    table.click_row(0, RowClick::Replace);
    table.click_row(2, RowClick::Extend);
    table.set_sort(Some((0, true)));
    let rows = table.export_rows(None, Err("")).expect("rows");
    assert_eq!(rows.selected, [2, 1, 0]);
    table.set_filter("alice");
    let rows = table.export_rows(None, Err("")).expect("rows");
    assert!(rows.selected.is_empty());
    assert_eq!(rows.count(ExportScope::Matching), Some(1));
    assert_eq!(rows.count(ExportScope::Loaded), Some(4));
}

#[test]
fn a_lone_ticked_checkbox_in_a_table_is_still_a_deliberate_choice() {
    let open_table = ExportOrigin::Table(("public".to_owned(), "users".to_owned()));
    let result = sample();
    let rows = ExportRows {
        result: &result,
        order: None,
        matching: None,
        selected: vec![1],
        explicit: true,
        total: Some(4),
        complete: Err(""),
    };
    // A lone focused cell is not an explicit choice (see `the_first_scope_fits_what_was_opened`),
    // but a lone ticked checkbox is.
    assert_eq!(initial_scope(&open_table, &rows), ExportScope::Selected);
}

#[test]
fn there_is_nothing_to_block_without_an_open_row_panel() {
    assert!(!blocked_by_row_panel(None));
}

#[test]
fn a_complete_table_export_waits_for_an_open_transaction() {
    let source = UiExportSource::Table {
        schema: "public".into(),
        table: "orders".into(),
        condition: None,
        sorts: Vec::new(),
    };
    assert!(outside_transaction(source.clone(), false).is_ok());
    assert_eq!(outside_transaction(source, true).err(), Some(OPEN_TRANSACTION));
}

#[test]
fn parquet_is_offered_but_has_no_text_preview() {
    use super::super::export::WORKBENCH_EXPORT_FORMATS;

    assert_eq!(preview(ExportFormat::Parquet), None);
    for format in [ExportFormat::Ndjson, ExportFormat::Parquet] {
        assert!(WORKBENCH_EXPORT_FORMATS.contains(&format), "{format:?}");
    }
}
