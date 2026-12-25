//! Tests for `../table_data_filter.rs`.
use super::*;

#[test]
fn a_header_click_writes_the_sort_it_applies() {
    let sort = |descending| UiTableDataSort {
        column: "created at".to_owned(),
        descending,
    };
    assert_eq!(header_sort(Some(sort(false))), "\"created at\" ASC");
    assert_eq!(header_sort(Some(sort(true))), "\"created at\" DESC");
    assert_eq!(header_sort(None), "");
}

#[test]
fn the_primary_key_settles_every_order() {
    let sort = |column: &str, descending| UiTableDataSort {
        column: column.to_owned(),
        descending,
    };
    let key = ["tenant".to_owned(), "id".to_owned()];
    assert_eq!(settled_order(&[], &key), [sort("tenant", false), sort("id", false)]);
    assert_eq!(
        settled_order(&[sort("id", true)], &key),
        [sort("id", true), sort("tenant", false)]
    );
    assert!(settled_order(&[], &[]).is_empty());
}
