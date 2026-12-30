use super::super::table_data_edit::tests::two_rows;
use super::*;

#[test]
fn widths_fit_short_columns_long_headers_and_sampled_values() {
    let (mut result, _) = two_rows();
    let mut widths = ColumnWidths::default();
    widths.fit(&result);
    let id = widths.get("id");
    assert!(id >= px(60.) && id < px(120.));
    let short = widths.get("name");
    result.rows[1][1] = UiCell::Text("x".repeat(1000));
    widths.fit(&result);
    assert_eq!(widths.get("name"), px(320.));
    result.rows.clear();
    result.columns[1].name = "longer_column_header".into();
    widths.fit(&result);
    assert!(widths.get("longer_column_header") > short);
}

#[test]
fn only_columns_resized_by_hand_keep_their_width_after_reload() {
    let (mut result, _) = two_rows();
    let mut widths = ColumnWidths::default();
    widths.fit(&result);
    let original = widths.get("name");
    widths.resize("name", original);
    widths.resize("id", px(205.));
    result.rows[0][1] = UiCell::Text("wider than the previous page".into());
    result.columns.swap(0, 1);
    for row in &mut result.rows {
        row.swap(0, 1);
    }
    widths.fit(&result);
    assert_eq!(widths.get("id"), px(205.));
    assert!(widths.get("name") > original);
}

#[test]
fn row_numbers_have_distinct_non_color_change_markers() {
    assert_eq!(row_marker(Some(RowState::Clean)), None);
    assert_eq!(row_marker(Some(RowState::Modified)), Some(("✎", "Modified")));
    assert_eq!(row_marker(Some(RowState::Deleted)), Some(("−", "Deleted")));
    assert_eq!(row_marker(Some(RowState::Conflict)), Some(("!", "Conflict")));
    assert_eq!(row_marker(None), Some(("+", "New row")));
    assert_eq!(row_number_width(500), px(88.));
    assert!(row_number_width(1_000_000) > row_number_width(500));
}
