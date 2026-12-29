use std::collections::HashSet;

use super::*;

#[test]
fn diff_field_scope_ids_stay_unique_for_duplicate_column_names() {
    let columns = ["id", "amount", "amount", "status", "amount"];
    let mut seen = std::collections::HashMap::new();
    let ids: Vec<_> = columns
        .iter()
        .map(|column| {
            let occurrence = seen.entry(*column).or_insert(0);
            let id = diff_field_scope_id(column, *occurrence);
            *occurrence += 1;
            id
        })
        .collect();

    let unique: HashSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), columns.len());
    assert_eq!(
        diff_field_scope_id("id", 0),
        (gpui_kit::ElementId::from("snapshot-diff-field"), "id".to_owned()).into()
    );
}
