use super::{display_rule, relationship_sentence};

#[test]
fn rule_falls_back_to_not_reported_when_the_provider_leaves_it_blank() {
    assert_eq!(display_rule(""), "Not reported");
    assert_eq!(display_rule("   "), "Not reported");
    assert_eq!(display_rule("CASCADE"), "CASCADE");
}

#[test]
fn relationship_sentence_names_both_endpoints() {
    let sentence = relationship_sentence("orders", "users");
    assert_eq!(sentence, "Many orders rows can reference one users row.");
}
