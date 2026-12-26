use super::*;

#[test]
fn keeps_safe_characters_and_replaces_the_rest() {
    assert_eq!(sanitize_file_name("orders-v1 vs v2.json"), "orders-v1_vs_v2.json");
    assert_eq!(sanitize_file_name("a/b\\c:d"), "a_b_c_d");
}
