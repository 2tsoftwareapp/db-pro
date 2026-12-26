use db_pro_protocol::UiTableIndex;

use super::*;

fn index(unique: bool, predicate: Option<&str>) -> UiTableIndex {
    UiTableIndex {
        name: "idx".to_owned(),
        columns: vec!["id".to_owned()],
        unique,
        method: "btree".to_owned(),
        primary: false,
        include_columns: Vec::new(),
        predicate: predicate.map(str::to_owned),
        definition: String::new(),
    }
}

#[test]
fn no_indexes_do_not_qualify() {
    assert!(!has_qualifying_unique_index(&[]));
}

#[test]
fn a_non_unique_index_does_not_qualify() {
    assert!(!has_qualifying_unique_index(&[index(false, None)]));
}

#[test]
fn a_partial_unique_index_does_not_qualify() {
    assert!(!has_qualifying_unique_index(&[index(true, Some("id > 0"))]));
}

#[test]
fn a_plain_unique_index_qualifies() {
    assert!(has_qualifying_unique_index(&[index(false, None), index(true, None)]));
}
