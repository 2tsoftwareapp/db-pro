use super::*;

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
