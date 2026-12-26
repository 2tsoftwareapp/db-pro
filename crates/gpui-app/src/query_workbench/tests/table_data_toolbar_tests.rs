use db_pro_core::domain::schema::RelationKind;

use super::*;

#[test]
fn every_table_has_a_tab_and_data_comes_first() {
    let labels: Vec<_> = view_tabs(None).iter().map(|tab| tab.label()).collect();
    assert_eq!(labels[0], "Data");
    for mode in [
        TablePreviewMode::Record,
        TablePreviewMode::Properties,
        TablePreviewMode::Ddl,
        TablePreviewMode::Profile,
    ] {
        assert!(labels.contains(&mode.label()), "{} has no tab", mode.label());
    }
    assert!(!labels.contains(&TablePreviewMode::Structure.label()));
    assert!(!labels.contains(&TablePreviewMode::Definition.label()));
    assert!(!labels.contains(&TablePreviewMode::Refresh.label()));
}

#[test]
fn a_view_gets_a_structure_tab_instead_of_properties() {
    let labels: Vec<_> = view_tabs(Some(RelationKind::View))
        .iter()
        .map(|tab| tab.label())
        .collect();
    assert!(labels.contains(&TablePreviewMode::Structure.label()));
    assert!(!labels.contains(&TablePreviewMode::Properties.label()));
}

#[test]
fn a_view_gets_a_definition_tab_but_not_refresh() {
    let labels: Vec<_> = view_tabs(Some(RelationKind::View))
        .iter()
        .map(|tab| tab.label())
        .collect();
    assert!(labels.contains(&TablePreviewMode::Definition.label()));
    assert!(!labels.contains(&TablePreviewMode::Refresh.label()));
}

#[test]
fn a_materialized_view_gets_both_definition_and_refresh_tabs() {
    let labels: Vec<_> = view_tabs(Some(RelationKind::MaterializedView))
        .iter()
        .map(|tab| tab.label())
        .collect();
    assert!(labels.contains(&TablePreviewMode::Definition.label()));
    assert!(labels.contains(&TablePreviewMode::Refresh.label()));
}

#[test]
fn relation_kind_labels_are_honest_about_the_object() {
    assert_eq!(relation_kind_label(None), "Table");
    assert_eq!(relation_kind_label(Some(RelationKind::View)), "View");
    assert_eq!(
        relation_kind_label(Some(RelationKind::MaterializedView)),
        "Materialized View"
    );
}

#[test]
fn a_bulk_action_says_how_many_rows_it_is_about() {
    assert_eq!(targets_label("Update", 0), "Update One");
    assert_eq!(targets_label("Update", 1), "Update One");
    assert_eq!(targets_label("Delete", 3), "Bulk Delete (3)");
}
