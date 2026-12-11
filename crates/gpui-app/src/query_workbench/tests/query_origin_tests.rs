use super::QueryOrigin;

#[test]
fn position_maps_to_editor_line_after_unicode_comment() {
    let buffer = "-- café\nSELECT 1";
    let start = buffer.find("SELECT").unwrap();
    let origin = QueryOrigin::from_buffer(buffer, start..buffer.len());
    assert_eq!(origin.sql, "SELECT 1");
    assert_eq!(origin.line_column(1), Some((2, 1)));
    assert_eq!(origin.line_column(8), Some((2, 8)));
}

#[test]
fn first_line_column_is_offset_by_statement_start() {
    let buffer = "  café\nSELECT";
    let origin = QueryOrigin::from_buffer(buffer, 0..buffer.len());
    assert_eq!(origin.line_column(1), Some((1, 3)));
    assert_eq!(origin.line_column(6), Some((2, 1)));
}

#[test]
fn zero_position_has_no_location() {
    let origin = QueryOrigin::from_buffer("SELECT 1", 0..8);
    assert_eq!(origin.line_column(0), None);
}
