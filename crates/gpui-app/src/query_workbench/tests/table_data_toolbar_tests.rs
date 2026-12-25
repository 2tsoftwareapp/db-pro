use super::*;

#[test]
fn every_view_has_a_tab_and_data_comes_first() {
    let labels = VIEW_TABS.map(ViewTab::label);
    assert_eq!(labels[0], "Data");
    for mode in [
        TablePreviewMode::Record,
        TablePreviewMode::Structure,
        TablePreviewMode::Ddl,
        TablePreviewMode::Profile,
    ] {
        assert!(labels.contains(&mode.label()), "{} has no tab", mode.label());
    }
}
