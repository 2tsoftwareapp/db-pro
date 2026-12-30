use super::*;

#[test]
fn result_copy_rejects_partial_cells_and_whole_rows() {
    let full = UiCell::Text("x".repeat(db_pro_protocol::MAX_CELL_TEXT_BYTES));
    assert!(check_copy_cells([&full, &UiCell::Null]).is_ok());
    let partial = format!("{}…", "x".repeat(db_pro_protocol::MAX_CELL_TEXT_BYTES));
    for cell in [
        UiCell::Text(partial.clone()),
        UiCell::Json(partial.clone()),
        UiCell::Bytes(partial),
    ] {
        assert!(check_copy_cells([&cell]).is_err());
        assert!(check_copy_cells([&full, &cell]).is_err());
    }
}

#[test]
fn numeric_columns_align_by_declared_type() {
    for data_type in [
        "INTEGER",
        "BIGINT",
        "SMALLINT",
        "SERIAL",
        "REAL",
        "NUMERIC(12,2)",
        "DECIMAL",
        "DOUBLE PRECISION",
        "FLOAT",
    ] {
        assert!(is_numeric_column(data_type), "{data_type}");
    }
    for data_type in ["TEXT", "VARCHAR(50)", "BOOLEAN", "JSON", "BLOB", "INTERVAL"] {
        assert!(!is_numeric_column(data_type), "{data_type}");
    }
}

fn numbered_table(rows: usize, limit: u64) -> QueryResultTable {
    let result = UiQueryResult {
        columns: vec![db_pro_protocol::UiColumn {
            name: "id".to_owned(),
            data_type: "integer".to_owned(),
            nullable: false,
        }],
        rows: (1..=rows).map(|id| vec![UiCell::Number(id.to_string())]).collect(),
        row_count: rows as u64,
        duration_ms: 1,
    };
    let output = UiQueryExecutionOutput {
        statements: vec![UiStatementOutput {
            statement_index: 0,
            result_set: Some(result),
            affected_rows: None,
            duration_ms: 1,
            message: None,
            error: None,
        }],
        total_duration_ms: 1,
    };
    let mut table = QueryResultTable::new(Rc::new(output), 0);
    table.set_row_limit(Some(limit));
    table
}

fn first_cell(table: &QueryResultTable, row: usize) -> Option<String> {
    table.row(row).map(|cells| cell_text(&cells[0]))
}

#[test]
fn rows_of_a_page_follow_the_sort_order() {
    let mut table = numbered_table(5, 2);
    table.go_to_page(1);
    assert_eq!(first_cell(&table, 0).as_deref(), Some("3"));
    table.set_sort(Some((0, true)));
    assert_eq!(first_cell(&table, 0).as_deref(), Some("3"));
    table.go_to_page(9);
    assert_eq!(first_cell(&table, 0).as_deref(), Some("1"));
    assert_eq!(table.source_row_index(0), Some(0));
}

#[test]
fn filtering_returns_to_the_first_page_and_copies_every_match() {
    let mut table = numbered_table(30, 2);
    table.go_to_page(3);
    table.set_filter("1");
    assert_eq!(first_cell(&table, 0).as_deref(), Some("1"));
    let (_, rows) = table.visible_rows_snapshot().expect("rows");
    assert_eq!(rows.len(), 12);
}

#[test]
fn date_and_time_columns_are_recognised_by_type() {
    for data_type in ["timestamptz", "TIMESTAMP", "date", "DATETIME", "time"] {
        assert!(is_temporal_column(data_type), "{data_type}");
    }
    for data_type in ["text", "integer", "interval"] {
        assert!(!is_temporal_column(data_type), "{data_type}");
    }
}
