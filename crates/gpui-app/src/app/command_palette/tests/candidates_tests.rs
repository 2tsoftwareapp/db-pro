use super::title_match_ranges;

#[test]
fn highlights_first_substring_before_a_fuzzy_match() {
    let title = "C first · CID cid";
    let ranges = title_match_ranges(" cid ", title);
    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0], 11..14);
    assert_eq!(&title[ranges[0].clone()], "CID");
}

#[test]
fn highlights_fuzzy_characters_at_original_utf8_byte_offsets() {
    let title = "📁_équipe_項目";
    let ranges = title_match_ranges("éM", title);
    assert!(ranges.is_empty());
    let ranges = title_match_ranges("éE項", title);
    assert_eq!(ranges, [5..7, 11..12, 13..16]);
    let matched: String = ranges.into_iter().map(|range| &title[range]).collect();
    assert_eq!(matched, "ée項");
}

#[test]
fn does_not_highlight_a_partial_or_empty_match() {
    assert!(title_match_ranges("ordx", "orders").is_empty());
    assert!(title_match_ranges(" ", "orders").is_empty());
}
