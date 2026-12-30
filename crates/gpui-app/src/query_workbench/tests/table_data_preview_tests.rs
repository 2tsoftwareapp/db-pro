use super::super::table_data_edit::tests::two_rows;
use super::super::table_data_grid::parse_tsv;
use super::*;
use db_pro_protocol::UiCell;

#[test]
fn preview_clipboard_round_trips_null_and_literal_text() {
    for text in ["NULL", r"\N", r"\\N", "a\tb\n\"quoted\"", ""] {
        let (mut result, mut info) = two_rows();
        info.columns[1].nullable = true;
        let copied = [UiCell::Null, UiCell::Text(text.into())];
        let rows = copied
            .iter()
            .map(|cell| vec![format_copy_cell(cell)])
            .collect::<Vec<_>>();
        let values = parse_tsv(&encode_preview_tsv(&rows));
        let mut edit = TableDataEdit::new();
        stage_preview_paste(&mut edit, &result, &info, &[0, 1], &[1], &values).unwrap();
        edit.overlay(&mut result, &info);
        assert_eq!(result.rows[0][1], copied[0]);
        assert_eq!(result.rows[1][1], copied[1]);
    }
}

#[test]
fn preview_paste_never_overwrites_a_truncated_original() {
    let (mut result, mut info) = two_rows();
    info.columns[1].nullable = true;
    result.rows[1][1] = UiCell::Text(format!("{}…", "x".repeat(db_pro_protocol::MAX_CELL_TEXT_BYTES)));
    for text in ["normal\nreplacement", "normal\n\\N"] {
        let mut edit = TableDataEdit::new();
        let error = stage_preview_paste(&mut edit, &result, &info, &[0, 1], &[1], &parse_tsv(text)).unwrap_err();
        assert!(error.contains("truncated"));
        assert!(edit.mutations().is_empty());
    }
}

#[test]
fn preview_paste_rejects_null_in_required_column_atomically() {
    let (result, info) = two_rows();
    let mut edit = TableDataEdit::new();
    edit.stage_edit(&result, &info, 0, 1, "keep").unwrap();
    let values = parse_tsv("new\n\\N");
    let error = stage_preview_paste(&mut edit, &result, &info, &[0, 1], &[1], &values).unwrap_err();
    assert!(error.contains("NOT NULL"));
    let mut shown = result.clone();
    edit.overlay(&mut shown, &info);
    assert_eq!(shown.rows[0][1], UiCell::Text("keep".into()));
    assert_eq!(shown.rows[1], result.rows[1]);
}

fn total_key(
    connection_id: &str,
    schema: &str,
    table: &str,
    condition: Option<db_pro_protocol::UiRowCondition>,
) -> TableDataTotalKey {
    TableDataTotalKey {
        connection_id: connection_id.to_owned(),
        schema: schema.to_owned(),
        table: table.to_owned(),
        condition,
    }
}

#[test]
fn reuses_total_only_for_the_same_connection_table_and_condition() {
    let condition = Some(db_pro_protocol::UiRowCondition::IsNull(
        db_pro_protocol::UiConditionColumn {
            name: "status".to_owned(),
            data_type: "text".to_owned(),
        },
    ));
    let cached_key = total_key("conn-a", "public", "orders", condition.clone());
    let cached = Some((cached_key, 42));

    assert_eq!(
        reusable_table_total(None, &total_key("conn-a", "public", "orders", condition.clone())),
        None
    );
    assert_eq!(
        reusable_table_total(cached.as_ref(), &total_key("conn-a", "public", "orders", condition)),
        Some(42)
    );
    assert_eq!(
        reusable_table_total(cached.as_ref(), &total_key("conn-b", "public", "orders", None)),
        None
    );
    assert_eq!(
        reusable_table_total(cached.as_ref(), &total_key("conn-a", "other", "orders", None)),
        None
    );
    assert_eq!(
        reusable_table_total(cached.as_ref(), &total_key("conn-a", "public", "customers", None)),
        None
    );
    assert_eq!(
        reusable_table_total(cached.as_ref(), &total_key("conn-a", "public", "orders", None)),
        None
    );
}

#[test]
fn filtered_preview_indices_preserve_source_rows_for_record_and_copy() {
    let result = UiQueryResult {
        columns: vec![],
        rows: vec![
            vec![db_pro_protocol::UiCell::Text("hidden".to_owned())],
            vec![db_pro_protocol::UiCell::Text("match one".to_owned())],
            vec![db_pro_protocol::UiCell::Text("hidden".to_owned())],
            vec![db_pro_protocol::UiCell::Text("match two".to_owned())],
        ],
        row_count: 4,
        duration_ms: 0,
    };

    assert_eq!(filtered_preview_indices(&result, "match"), vec![1, 3]);
    assert_eq!(filtered_preview_indices(&result, ""), vec![0, 1, 2, 3]);
}

#[test]
fn copy_bounds_follow_the_pinned_order_and_ignore_hidden_cells() {
    let shown = [3, 0, 2];
    assert_eq!(coordinate_bounds(&[(1, 3), (2, 0), (1, 1)], &shown), Some((1, 2, 0, 1)));
    assert_eq!(coordinate_bounds(&[(1, 1)], &shown), None);
}
