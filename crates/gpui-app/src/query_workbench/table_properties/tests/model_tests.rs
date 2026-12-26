use super::super::fixture::{column, orders};
use super::*;

fn edit(key: ObjectKey, from: Option<ObjectSpec>, to: Option<ObjectSpec>) -> StagedEdit {
    StagedEdit {
        key,
        from,
        to,
        options: ChangeOptions::default(),
    }
}

#[test]
fn every_object_of_the_table_can_be_found_by_its_key() {
    let table = orders();
    for (list, name) in [
        (ObjectList::Columns, "id"),
        (ObjectList::Constraints, "orders_pkey"),
        (ObjectList::ForeignKeys, "orders_customer_fkey"),
        (ObjectList::Indexes, "orders_status_idx"),
        (ObjectList::Triggers, "orders_touch"),
        (ObjectList::Grants, "reader"),
        (ObjectList::Policies, "own_rows"),
    ] {
        let spec = server_spec(&table, &ObjectKey::existing(list, name));
        assert_eq!(spec.as_ref().map(ObjectSpec::name), Some(name), "{list:?}");
        assert_eq!(server_spec(&table, &ObjectKey::existing(list, "missing")), None);
    }
}

#[test]
fn direct_and_inherited_grants_of_one_role_are_different_objects() {
    let table = orders();
    let grants = &table.access.as_ref().unwrap().grants;
    assert_ne!(grant_id(&grants[1]), grant_id(&grants[2]));
    let inherited = ObjectKey::existing(ObjectList::Grants, grant_id(&grants[2]));
    let locks = object_locks(&table, &inherited);
    assert!(locks.edit.unwrap().contains("staff"));
    assert!(locks.drop.is_some());
    assert_eq!(
        object_locks(&table, &ObjectKey::existing(ObjectList::Grants, "reader")),
        ObjectLocks::default()
    );
}

#[test]
fn an_index_behind_a_constraint_is_changed_through_the_constraint() {
    let table = orders();
    let locks = object_locks(&table, &ObjectKey::existing(ObjectList::Indexes, "orders_pkey"));
    assert!(locks.edit.is_some() && locks.drop.is_some());
    let free = object_locks(&table, &ObjectKey::existing(ObjectList::Indexes, "orders_status_idx"));
    assert_eq!(free, ObjectLocks::default());
}

#[test]
fn staging_keeps_one_change_per_object_and_forgets_edits_that_change_nothing() {
    let key = ObjectKey::existing(ObjectList::Columns, "id");
    let from = ObjectSpec::Column(column("id", "bigint"));
    let mut staging = Staging::default();
    staging.put(edit(
        key.clone(),
        Some(from.clone()),
        Some(ObjectSpec::Column(column("id", "text"))),
    ));
    staging.put(edit(key.clone(), Some(from.clone()), None));
    assert_eq!(staging.len(), 1);
    assert!(staging.has_drops());
    staging.put(edit(key, Some(from.clone()), Some(from)));
    assert!(staging.is_empty());
}

#[test]
fn the_summary_counts_each_kind_of_change() {
    let mut staging = Staging::default();
    let first = staging.new_key(ObjectList::Columns);
    let second = staging.new_key(ObjectList::Columns);
    assert_ne!(first, second);
    staging.put(edit(first, None, Some(ObjectSpec::Column(column("note", "text")))));
    assert_eq!(staging.summary(), "1 staged change (1 create)");
    staging.put(edit(
        ObjectKey::existing(ObjectList::Columns, "id"),
        Some(ObjectSpec::Column(column("id", "bigint"))),
        None,
    ));
    let on = RowSecurity {
        enabled: true,
        forced: false,
    };
    staging.set_security(RowSecurity::default(), on);
    assert_eq!(staging.summary(), "3 staged changes (1 create, 1 edit, 1 drop)");
    assert_eq!(staging.count_in(TableSection::Columns), 2);
    assert_eq!(staging.count_in(TableSection::Permissions), 1);
    assert_eq!(staging.security(RowSecurity::default()), on);

    let changes = staging.changes(true);
    assert_eq!(changes.len(), 3);
    assert!(changes[1].options.cascade);
    staging.set_security(RowSecurity::default(), RowSecurity::default());
    assert_eq!(staging.len(), 2);
}
