use super::super::fixture::{column, orders};
use super::super::model::StagedEdit;
use super::*;
use db_pro_core::domain::table_design::ChangeOptions;

const LISTS: [ObjectList; 9] = [
    ObjectList::Columns,
    ObjectList::Constraints,
    ObjectList::ForeignKeys,
    ObjectList::Inbound,
    ObjectList::Indexes,
    ObjectList::Triggers,
    ObjectList::Statistics,
    ObjectList::Grants,
    ObjectList::Policies,
];

fn stage(staging: &mut Staging, key: ObjectKey, from: Option<ObjectSpec>, to: Option<ObjectSpec>) {
    staging.put(StagedEdit {
        key,
        from,
        to,
        options: ChangeOptions::default(),
    });
}

#[test]
fn every_row_fills_every_column_of_its_list() {
    let table = orders();
    for list in LISTS {
        let rows = rows(&table, &Staging::default(), list);
        assert!(!rows.is_empty(), "{list:?}");
        for row in rows {
            assert_eq!(row.cells.len(), columns(list).len(), "{list:?}");
        }
    }
}

#[test]
fn staged_objects_show_what_they_will_become() {
    let table = orders();
    let mut staging = Staging::default();
    let id = ObjectKey::existing(ObjectList::Columns, "id");
    let from = server_spec(&table, &id);
    stage(
        &mut staging,
        id,
        from,
        Some(ObjectSpec::Column(column("order_id", "text"))),
    );
    let customer = ObjectKey::existing(ObjectList::Columns, "customer_id");
    let from = server_spec(&table, &customer);
    stage(&mut staging, customer.clone(), from, None);
    let new = staging.new_key(ObjectList::Columns);
    stage(
        &mut staging,
        new,
        None,
        Some(ObjectSpec::Column(column("note", "text"))),
    );

    let rows = rows(&table, &staging, ObjectList::Columns);
    let shown: Vec<_> = rows
        .iter()
        .map(|row| (row.cells[0].text.as_str(), row.staged))
        .collect();
    assert_eq!(
        shown,
        [
            ("order_id", Some(StagedKind::Edit)),
            ("customer_id", Some(StagedKind::Drop)),
            ("note", Some(StagedKind::Create)),
        ]
    );
    assert_eq!(rows[1].cells[4], Cell::tag("STAGED DROP", Tone::Danger));
    assert_eq!(groups(&rows), [(STAGED_GROUP.to_owned(), 3)]);
    // The form of a dropped object still shows what is lost.
    let spec = current_spec(&table, &staging, &customer);
    assert_eq!(spec.as_ref().map(ObjectSpec::name), Some("customer_id"));
}

#[test]
fn the_filter_searches_every_cell_inside_the_chosen_group() {
    let table = orders();
    let all = || rows(&table, &Staging::default(), ObjectList::Indexes);
    assert_eq!(filtered(all(), None, " STATUS ").len(), 1);
    assert_eq!(filtered(all(), Some("btree"), "").len(), 2);
    assert_eq!(filtered(all(), Some("gin"), "").len(), 0);
}

#[test]
fn a_column_names_the_key_it_belongs_to() {
    let rows = rows(&orders(), &Staging::default(), ObjectList::Columns);
    assert_eq!(rows[0].cells[4].text, "PRIMARY KEY");
    assert_eq!(rows[1].cells[4].text, "FK → customers");
}

#[test]
fn an_unindexed_foreign_key_is_flagged() {
    let rows = rows(&orders(), &Staging::default(), ObjectList::ForeignKeys);
    assert_eq!(rows[0].cells[4], Cell::tag("NOT INDEXED", Tone::Warning));
}
