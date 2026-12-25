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
