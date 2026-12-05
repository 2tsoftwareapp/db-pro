//! Tests for `../snippet_session.rs`.

use super::{SnippetMove, SnippetSession};

#[test]
fn sql_parameters_are_not_treated_as_tab_stops() {
    let (text, session) = SnippetSession::expand("INSERT INTO ${1:table_name} VALUES ($1, $2);");
    assert_eq!(text, "INSERT INTO table_name VALUES ($1, $2);");
    let session = session.expect("one stop");
    assert_eq!(session.active_index(), Some(1));
    assert_eq!(session.active_range(), Some((12, 22)));
}

#[test]
fn template_without_stops_returns_none_session() {
    let (text, session) = SnippetSession::expand("SELECT * FROM users WHERE id = $1;");
    assert_eq!(text, "SELECT * FROM users WHERE id = $1;");
    assert!(session.is_none());
}

#[test]
fn tab_and_shift_tab_navigate_stops_with_dollar_zero_last() {
    let (text, session) = SnippetSession::expand("SELECT ${2:col} FROM ${1:tbl} WHERE ${0}");
    assert_eq!(text, "SELECT col FROM tbl WHERE ");
    let mut session = session.expect("three stops");
    assert_eq!(session.active_index(), Some(1));
    assert_eq!(session.active_range(), Some((16, 19)));

    assert_eq!(session.advance_tab(), SnippetMove::Select(7, 10));
    assert_eq!(session.active_index(), Some(2));

    assert_eq!(session.retreat_shift_tab(), SnippetMove::Select(16, 19));
    assert_eq!(session.active_index(), Some(1));

    // Clamps at first stop when retreating at index 0.
    assert_eq!(session.retreat_shift_tab(), SnippetMove::Select(16, 19));

    assert_eq!(session.advance_tab(), SnippetMove::Select(7, 10));
    assert_eq!(session.advance_tab(), SnippetMove::Select(26, 26));
    assert_eq!(session.active_index(), Some(0));

    assert_eq!(session.advance_tab(), SnippetMove::Finished);
    assert!(!session.is_active());
    assert_eq!(session.active_range(), None);
}

#[test]
fn editing_one_mirror_rewrites_all_sibling_stops_and_tracks_subsequent_stops() {
    let (mut text, session) = SnippetSession::expand("CREATE INDEX idx_${1:table} ON ${1:table} (${2:col});");
    let mut session = session.expect("two stops");
    let (start, end) = session.active_range().unwrap();
    assert_eq!(&text[start..end], "table");

    assert!(session.apply_to_string(start, end, "orders", &mut text));
    assert_eq!(text, "CREATE INDEX idx_orders ON orders (col);");
    assert_eq!(session.active_stop_ranges(), vec![(17, 23), (27, 33)]);

    // Tabbing to ${2:col} must land on the shifted offset of `col`.
    let SnippetMove::Select(col_start, col_end) = session.advance_tab() else {
        panic!("expected second stop");
    };
    assert_eq!(&text[col_start..col_end], "col");
}

#[test]
fn translate_shifts_all_stops_for_mid_document_insertion() {
    let (expanded, session) = SnippetSession::expand("SELECT ${1:id} FROM ${1:id}");
    assert_eq!(expanded, "SELECT id FROM id");
    let mut session = session.expect("stop");
    session.translate(10);
    assert_eq!(session.active_range(), Some((17, 19)));
    assert_eq!(session.active_stop_ranges(), vec![(17, 19), (25, 27)]);
}

#[test]
fn editing_outside_active_stop_exits_session() {
    let (mut text, session) = SnippetSession::expand("SELECT ${1:id} FROM users");
    let mut session = session.expect("stop");
    assert!(!session.apply_to_string(0, 0, "-- ", &mut text));
    assert!(!session.is_active());
    assert_eq!(session.active_range(), None);
}

#[test]
fn explicit_exit_deactivates_session() {
    let (_, session) = SnippetSession::expand("SELECT ${1:id}");
    let mut session = session.expect("stop");
    assert!(session.is_active());
    assert!(session.contains_cursor(8));
    session.exit();
    assert!(!session.is_active());
    assert!(!session.contains_cursor(8));
}

#[test]
fn clearing_mirrored_placeholder_to_empty_and_typing_char_by_char_stays_in_sync() {
    let (mut text, session) = SnippetSession::expand("WITH ${1:tbl} AS (SELECT * FROM ${1:tbl}) SELECT ${2:col};");
    assert_eq!(text, "WITH tbl AS (SELECT * FROM tbl) SELECT col;");
    let mut session = session.expect("two stops");
    let (start, end) = session.active_range().unwrap();
    assert_eq!(&text[start..end], "tbl");

    // Clear the placeholder to empty.
    assert!(session.apply_to_string(start, end, "", &mut text));
    assert_eq!(text, "WITH  AS (SELECT * FROM ) SELECT col;");
    assert_eq!(session.active_stop_ranges(), vec![(5, 5), (24, 24)]);

    // Type character by character: "u" -> "us" -> "users".
    let mut cursor = 5;
    for ch in ["u", "s", "e", "r", "s"] {
        assert!(session.apply_to_string(cursor, cursor, ch, &mut text));
        cursor += ch.len();
    }
    assert_eq!(text, "WITH users AS (SELECT * FROM users) SELECT col;");
    assert_eq!(session.active_stop_ranges(), vec![(5, 10), (29, 34)]);

    let SnippetMove::Select(col_start, col_end) = session.advance_tab() else {
        panic!("expected second stop");
    };
    assert_eq!(&text[col_start..col_end], "col");
}
