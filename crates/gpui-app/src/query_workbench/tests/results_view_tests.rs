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

#[test]
fn result_widths_keep_manual_sizes_and_distinguish_duplicate_names() {
    let mut table = numbered_table(2, 1);
    let result = Rc::make_mut(&mut table.output).statements[0]
        .result_set
        .as_mut()
        .unwrap();
    result.columns.push(result.columns[0].clone());
    result.rows[0].push(UiCell::Text("界".repeat(80)));
    let mut table = QueryResultTable::new(table.output, 0);
    assert!(table.widths[0] < table.widths[1]);
    assert_eq!(table.widths[1], px(320.));
    let mut saved = Default::default();
    table.save_widths(&[px(40.), px(155.), px(320.)], &mut saved);
    table.set_filter("1");
    assert_eq!(table.widths[0], px(155.));
    let mut next = QueryResultTable::new(table.output, 0);
    next.restore_widths(&saved);
    assert_eq!(next.widths, [px(155.), px(320.)]);
    assert_eq!(saved.len(), 1);
}

#[test]
fn result_number_selects_the_source_row_on_a_sorted_page() {
    let mut table = numbered_table(5, 2);
    table.set_sort(Some((0, true)));
    table.go_to_page(1);
    table.click_row(table.source_row_index(1).unwrap(), RowClick::Replace);
    assert!(table.is_selected(1));
    assert!(!table.is_selected(0));
    assert_eq!(table.selected_rows_count(), 1);
}

#[test]
fn a_changed_sort_is_reported_once_so_the_selection_can_be_dropped() {
    let mut table = numbered_table(3, 100);
    assert!(!table.take_resorted());
    table.set_sort(Some((0, true)));
    assert!(table.take_resorted());
    assert!(!table.take_resorted());
    table.set_sort(Some((0, true)));
    assert!(!table.take_resorted());
}
