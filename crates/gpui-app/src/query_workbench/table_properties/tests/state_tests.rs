use db_pro_core::domain::table_design::ChangeOptions;

use super::fixture::orders;
use super::model::{ObjectList, StagedEdit};
use super::*;

fn loaded() -> TablePropertiesState {
    let mut state = TablePropertiesState::default();
    state.finish_load(orders());
    state
}

fn stage_drop(state: &mut TablePropertiesState) {
    let key = ObjectKey::existing(ObjectList::Columns, "id");
    let from = server_spec(state.loaded.as_ref().unwrap(), &key);
    state.staging.put(StagedEdit {
        key,
        from,
        to: None,
        options: ChangeOptions::default(),
    });
}

#[test]
fn staged_and_running_changes_keep_the_table_open() {
    let mut state = loaded();
    assert!(!state.has_unsaved_changes());
    stage_drop(&mut state);
    assert!(state.has_unsaved_changes());
    assert_eq!(
        state.status_summary().as_deref(),
        Some("1 staged change (1 drop) · Not yet applied")
    );
    state.discard_edits();
    assert!(!state.has_unsaved_changes());

    state.run = Some(Run {
        request_id: RequestId(4),
        analyze: true,
    });
    assert!(state.has_unsaved_changes());
    assert!(state.owns_request(RequestId(4)));
    assert!(!state.owns_request(RequestId(5)));
}

#[test]
fn a_reload_keeps_the_selection_only_while_the_object_exists() {
    let mut state = loaded();
    state.selected = Some(ObjectKey::existing(ObjectList::Columns, "id"));
    state.finish_load(orders());
    assert!(state.selected.is_some());

    let mut without = orders();
    without.columns.clear();
    state.finish_load(without);
    assert_eq!(state.selected, None);
}

#[test]
fn rows_that_only_report_can_stay_selected() {
    let table = orders();
    let inbound = rows::reports::inbound_id(&table.inbound[0]);
    assert!(object_exists(
        &table,
        &ObjectKey::existing(ObjectList::Inbound, inbound)
    ));
    assert!(object_exists(
        &table,
        &ObjectKey::existing(ObjectList::Statistics, "id")
    ));
    assert!(!object_exists(
        &table,
        &ObjectKey::existing(ObjectList::Statistics, "gone")
    ));
}

#[test]
fn staged_columns_can_be_used_by_other_staged_objects() {
    let mut state = loaded();
    let key = state.staging.new_key(ObjectList::Columns);
    state.staging.put(StagedEdit {
        key,
        from: None,
        to: Some(model::ObjectSpec::Column(fixture::column("note", "text"))),
        options: ChangeOptions::default(),
    });
    let target = state.design_target(DriverType::Postgres).unwrap();
    assert_eq!(target.columns, ["id", "customer_id", "note"]);
}

#[test]
fn server_messages_end_with_one_full_stop() {
    assert_eq!(sentence("lock timeout"), "lock timeout.");
    assert_eq!(sentence("lock timeout. "), "lock timeout.");
}
