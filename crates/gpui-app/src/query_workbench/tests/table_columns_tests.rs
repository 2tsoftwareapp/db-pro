use super::*;

fn columns(names: &[&str]) -> Vec<UiColumn> {
    names
        .iter()
        .map(|name| UiColumn {
            name: (*name).to_owned(),
            data_type: "text".to_owned(),
            nullable: true,
        })
        .collect()
}

#[test]
fn a_hidden_column_keeps_the_positions_of_the_others() {
    let columns = columns(&["id", "status", "total"]);
    let mut hidden = HiddenColumns::default();
    hidden.toggle("status", &columns);
    assert_eq!(hidden.shown(&columns), [0, 2]);
    hidden.toggle("status", &columns);
    assert_eq!(hidden.shown(&columns), [0, 1, 2]);
}

#[test]
fn the_last_column_cannot_be_hidden() {
    let columns = columns(&["id", "status"]);
    let mut hidden = HiddenColumns::default();
    hidden.toggle("id", &columns);
    hidden.toggle("status", &columns);
    assert_eq!(hidden.shown(&columns), [1]);
    hidden.show_all();
    assert_eq!(hidden.shown(&columns), [0, 1]);
}

#[test]
fn a_reloaded_table_never_shows_nothing() {
    let mut hidden = HiddenColumns::default();
    hidden.toggle("id", &columns(&["id", "status"]));
    assert_eq!(hidden.shown(&columns(&["id"])), [0]);
}

#[test]
fn visible_keys_form_a_fixed_prefix_without_changing_source_indices() {
    let columns = columns(&["name", "id", "status", "tenant"]);
    let keys = ["tenant".to_owned(), "id".to_owned()];
    let mut hidden = HiddenColumns::default();
    assert_eq!(hidden.shown_with_keys(&columns, &keys), [1, 3, 0, 2]);
    hidden.toggle("id", &columns);
    assert_eq!(hidden.shown_with_keys(&columns, &keys), [3, 0, 2]);
    assert_eq!(hidden.shown_with_keys(&columns, &[]), [0, 2, 3]);
}
