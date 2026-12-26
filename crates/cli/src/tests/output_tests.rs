use super::*;

#[test]
fn null_displays_as_empty_text_but_as_json_null() {
    assert_eq!(cell_display(&CellValue::Null), "");
    assert_eq!(cell_to_json(&CellValue::Null), serde_json::Value::Null);
}

#[test]
fn numbers_round_trip_through_json_as_numbers_not_strings() {
    assert_eq!(cell_to_json(&CellValue::Int64(42)), serde_json::json!(42));
    assert_eq!(cell_to_json(&CellValue::Float64(1.5)), serde_json::json!(1.5));
}

#[test]
fn bytes_display_as_a_hex_literal_in_both_text_and_json() {
    let cell = CellValue::Bytes(vec![0xDE, 0xAD]);
    assert_eq!(cell_display(&cell), "\\xdead");
    assert_eq!(cell_to_json(&cell), serde_json::Value::String("\\xdead".to_owned()));
}

#[test]
fn json_cells_keep_their_native_shape_in_json_output() {
    let cell = CellValue::Json(serde_json::json!({"a": 1}));
    assert_eq!(cell_to_json(&cell), serde_json::json!({"a": 1}));
    assert_eq!(cell_display(&cell), "{\"a\":1}");
}

#[test]
fn text_like_variants_display_their_inner_string_verbatim() {
    assert_eq!(cell_display(&CellValue::Text("hello".into())), "hello");
    assert_eq!(cell_display(&CellValue::Uuid("u-1".into())), "u-1");
}
