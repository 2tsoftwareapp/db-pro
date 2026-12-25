use super::super::table_data_edit::tests::fixture;
use super::*;

#[test]
fn enum_colors_follow_the_meaning_of_the_label() {
    assert_eq!(enum_tone("paid"), EnumTone::Good);
    assert_eq!(enum_tone("unpaid"), EnumTone::Bad);
    assert_eq!(enum_tone("INACTIVE"), EnumTone::Bad);
    assert_eq!(enum_tone("active"), EnumTone::Good);
    assert_eq!(enum_tone("pending_review"), EnumTone::Waiting);
    assert_eq!(enum_tone("shipped"), EnumTone::Moving);
    assert_eq!(enum_tone("tier_2"), EnumTone::Neutral);
}

#[test]
fn column_looks_come_from_the_table_structure() {
    let (result, mut info) = fixture();
    info.columns[1].enum_labels = vec!["before".to_owned()];
    let looks = column_looks(&result, Some(&info));
    assert!(looks[0].is_primary_key && looks[0].is_numeric);
    assert_eq!(looks[1].type_label, "enum");
    assert!(!looks[1].is_read_only);
}

#[test]
fn without_a_primary_key_every_column_reads_only() {
    let (result, _) = fixture();
    assert!(column_looks(&result, None).iter().all(|look| look.is_read_only));
}
