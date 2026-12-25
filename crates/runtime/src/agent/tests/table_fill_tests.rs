use super::*;
use db_pro_core::domain::table_fill::TableFillColumn;

#[test]
fn the_array_is_found_inside_a_fence_or_a_sentence() {
    let rows = "[{\"id\": 1}]";
    assert_eq!(json_array(rows), Some(rows));
    assert_eq!(json_array("```json\n[{\"id\": 1}]\n```"), Some(rows));
    assert_eq!(json_array("Here are the rows: [{\"id\": 1}]"), Some(rows));
    assert_eq!(json_array("Here are [1] rows: [{\"id\": 1}] [as asked]"), Some(rows));
    assert_eq!(json_array("[{\"id\": 1}, {\"id\""), None);
    assert_eq!(json_array("I cannot help with that"), None);
    assert_eq!(json_array("] nothing ["), None);
}

#[test]
fn optional_parts_are_left_out_of_the_request() {
    let request = TableFillRequest {
        table: "public.orders".to_owned(),
        rows: 1,
        columns: vec![TableFillColumn {
            name: "status".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let sent = serde_json::to_string(&request).unwrap();
    assert!(!sent.contains("examples"));
    assert!(!sent.contains("given"));
    assert!(!sent.contains("references"));
}
