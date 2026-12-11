use super::*;

#[test]
fn block_comment_wraps_and_unwraps_unicode_selection() {
    let (wrapped, range) = toggle_block_comment("SELECT 名", 0..10);
    assert_eq!(wrapped, "/*SELECT 名*/");
    assert_eq!(&wrapped[range], "SELECT 名");

    let (unwrapped, range) = toggle_block_comment(&wrapped, 0..wrapped.len());
    assert_eq!(unwrapped, "SELECT 名");
    assert_eq!(&unwrapped[range], "SELECT 名");
}

#[test]
fn block_comment_handles_empty_selection() {
    let (text, range) = toggle_block_comment("ab", 1..1);
    assert_eq!(text, "a/**/b");
    assert_eq!(range, 3..3);
}

#[test]
fn duplicate_selection_and_line_without_trailing_newline() {
    let (selected, range) = duplicate("αβ", 0..4);
    assert_eq!(selected, "αβαβ");
    assert_eq!(&selected[range], "αβ");

    let (line, range) = duplicate("SELECT 名", 4..4);
    assert_eq!(line, "SELECT 名\nSELECT 名");
    assert_eq!(&line[range], "SELECT 名");
}

#[test]
fn duplicate_empty_selection_duplicates_an_empty_last_line() {
    let (text, range) = duplicate("a\n", 2..2);
    assert_eq!(text, "a\n\n");
    assert_eq!(range, 3..3);
}

#[test]
fn move_single_and_multiline_blocks_preserving_selection() {
    let (up, range) = move_lines("one\ntwo\nthree", 4..7, false);
    assert_eq!(up, "two\none\nthree");
    assert_eq!(&up[range], "two");

    let (down, range) = move_lines("one\ntwo\nthree\nfour", 4..13, true);
    assert_eq!(down, "one\nfour\ntwo\nthree");
    assert_eq!(&down[range], "two\nthree");
}

#[test]
fn moving_lines_at_first_and_last_boundaries_is_a_noop() {
    let text = "one\ntwo";
    assert_eq!(move_lines(text, 0..3, false), (text.to_owned(), 0..3));
    assert_eq!(move_lines(text, 4..7, true), (text.to_owned(), 4..7));
}

#[test]
fn case_conversion_preserves_unicode_and_updates_expanded_range() {
    let (upper, range) = change_case("ß x", 0..2, true);
    assert_eq!(upper, "SS x");
    assert_eq!(&upper[range], "SS");

    let (lower, range) = change_case("Ä BC", 0..2, false);
    assert_eq!(lower, "ä BC");
    assert_eq!(&lower[range], "ä");
}

#[test]
fn tab_completes_only_a_word_that_ends_its_line() {
    assert!(tab_completes_word("SELECT * FROM AP_TE", 19));
    assert!(tab_completes_word("SELECT a_1  \nFROM t", 10));
    assert!(tab_completes_word("名前", "名前".len()));
    assert!(!tab_completes_word("SELECT ", 7));
    assert!(!tab_completes_word("SELECT x FROM t", 8));
    assert!(!tab_completes_word("", 0));
    assert!(!tab_completes_word("名前", 1));
}
