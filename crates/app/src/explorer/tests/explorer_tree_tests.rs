//! Tests for `../explorer_tree.rs` (moved out of the source file).

use super::shorten_data_type;

#[test]
fn long_unicode_data_type_truncates_without_panicking() {
    let data_type = format!("{}éxxxx", "a".repeat(12));
    assert!(!data_type.is_char_boundary(13));

    let shortened = shorten_data_type(&data_type);

    assert!(shortened.ends_with('…'));
    assert!(shortened.chars().count() <= 14);
}
