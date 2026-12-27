use super::{display_rule, relationship_sentence, Cardinality};

#[test]
fn rule_falls_back_to_not_reported_when_the_provider_leaves_it_blank() {
    assert_eq!(display_rule(""), "Not reported");
    assert_eq!(display_rule("   "), "Not reported");
    assert_eq!(display_rule("CASCADE"), "CASCADE");
}

#[test]
fn relationship_sentence_names_both_endpoints_for_a_many_to_one_edge() {
    let sentence = relationship_sentence("orders", "users", Cardinality::ManyToOne);
    assert_eq!(sentence, "Many orders rows can reference one users row.");
}

#[test]
fn relationship_sentence_matches_the_cardinality_badge_for_a_one_to_one_edge() {
    let sentence = relationship_sentence("orders", "users", Cardinality::OneToOne);
    assert_eq!(sentence, "Each orders row references at most one users row.");
}
