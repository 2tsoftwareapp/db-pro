use super::*;

#[test]
fn connection_label_names_the_driver_once() {
    assert_eq!(connection_label("Analytics", "PostgreSQL"), "Analytics (PostgreSQL)");
    assert_eq!(connection_label("Sample (sqlite)", "SQLite"), "Sample (sqlite)");
}

#[test]
fn database_label_keeps_only_the_file_name() {
    assert_eq!(compact_database_label("/data/shop.sqlite"), "shop.sqlite");
    assert_eq!(compact_database_label("analytics"), "analytics");
}

#[test]
fn files_panel_is_offered_only_where_it_adds_something() {
    assert!(shows_files_panel(WorkspaceSection::Query));
    assert!(!shows_files_panel(WorkspaceSection::Files));
    assert!(!shows_files_panel(WorkspaceSection::Settings));
}
