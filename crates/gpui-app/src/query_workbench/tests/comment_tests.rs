//! Tests for `../comment.rs`.

use super::toggle_sql_line_comments;

#[test]
fn single_line_caret_toggles_comment_and_preserves_cursor_position() {
    let sql = "SELECT 1;\nSELECT 2;";
    let commented = toggle_sql_line_comments(sql, 4, 4);
    assert!(commented.changed);
    assert_eq!(commented.new_text, "-- SELECT 1;\nSELECT 2;");
    assert_eq!((commented.new_sel_start, commented.new_sel_end), (7, 7));

    let uncommented = toggle_sql_line_comments(&commented.new_text, 7, 7);
    assert!(uncommented.changed);
    assert_eq!(uncommented.new_text, sql);
    assert_eq!((uncommented.new_sel_start, uncommented.new_sel_end), (4, 4));
}

#[test]
fn indented_line_inserts_comment_after_whitespace() {
    let sql = "  SELECT * FROM orders;";
    let commented = toggle_sql_line_comments(sql, 0, 0);
    assert_eq!(commented.new_text, "  -- SELECT * FROM orders;");
    assert_eq!((commented.new_sel_start, commented.new_sel_end), (0, 0));

    let uncommented = toggle_sql_line_comments(&commented.new_text, 5, 5);
    assert_eq!(uncommented.new_text, sql);
    assert_eq!((uncommented.new_sel_start, uncommented.new_sel_end), (2, 2));
}

#[test]
fn multiline_selection_round_trips_and_skips_trailing_newline_line() {
    let sql = "SELECT 1;\nSELECT 2;\nSELECT 3;";
    // Trailing `\n` at byte 20 ends line 2 without touching line 3.
    let commented = toggle_sql_line_comments(sql, 0, 20);
    assert_eq!(commented.new_text, "-- SELECT 1;\n-- SELECT 2;\nSELECT 3;");
    assert_eq!((commented.new_sel_start, commented.new_sel_end), (0, 26));

    let uncommented = toggle_sql_line_comments(&commented.new_text, commented.new_sel_start, commented.new_sel_end);
    assert_eq!(uncommented.new_text, sql);
    assert_eq!((uncommented.new_sel_start, uncommented.new_sel_end), (0, 20));
}

#[test]
fn mixed_lines_comment_all_then_uncomment_all_skipping_blank_lines() {
    let sql = "-- SELECT 1;\n\nSELECT 2;";
    let commented = toggle_sql_line_comments(sql, 0, sql.len());
    assert_eq!(commented.new_text, "-- -- SELECT 1;\n\n-- SELECT 2;");

    let uncommented = toggle_sql_line_comments(&commented.new_text, commented.new_sel_start, commented.new_sel_end);
    assert_eq!(uncommented.new_text, sql);
}

#[test]
fn uncomment_handles_double_dash_without_space_and_blank_only_is_noop() {
    let compact = "--SELECT 1;";
    let uncommented = toggle_sql_line_comments(compact, 2, 2);
    assert!(uncommented.changed);
    assert_eq!(uncommented.new_text, "SELECT 1;");
    assert_eq!((uncommented.new_sel_start, uncommented.new_sel_end), (0, 0));

    let blank = "   \n  ";
    let noop = toggle_sql_line_comments(blank, 1, 4);
    assert!(!noop.changed);
    assert_eq!(noop.new_text, blank);
}

#[test]
fn crlf_and_utf8_selections_preserve_boundaries() {
    let sql = "SELECT 'héllo';\r\nSELECT 2;";
    let commented = toggle_sql_line_comments(sql, 8, sql.len());
    assert_eq!(commented.new_text, "-- SELECT 'héllo';\r\n-- SELECT 2;");
    let uncommented = toggle_sql_line_comments(&commented.new_text, commented.new_sel_start, commented.new_sel_end);
    assert_eq!(uncommented.new_text, sql);
}
