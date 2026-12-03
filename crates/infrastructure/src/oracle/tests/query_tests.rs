use super::*;

#[test]
fn dml_result_reports_rows_affected() {
    let mut result = OracleQueryResult::empty();
    result.rows_affected = 3;

    let mapped = map_result(result, Instant::now()).expect("DML result should map");

    assert_eq!(mapped.row_count, 3);
    assert!(mapped.columns.is_empty());
    assert!(mapped.rows.is_empty());
}
