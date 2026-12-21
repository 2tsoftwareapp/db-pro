use super::{filter_plugins, nav_matches, section_from_key, PluginsTab, SettingsSection};

#[test]
fn open_section_key_maps_all_datagrip_sections() {
    assert_eq!(section_from_key("general"), SettingsSection::General);
    assert_eq!(section_from_key("appearance"), SettingsSection::Appearance);
    assert_eq!(section_from_key("appearance_behavior"), SettingsSection::Appearance);
    assert_eq!(section_from_key("database"), SettingsSection::Database);
    assert_eq!(section_from_key("editor"), SettingsSection::Editor);
    assert_eq!(section_from_key("data_grid"), SettingsSection::DataGrid);
    assert_eq!(section_from_key("keybindings"), SettingsSection::Keybindings);
    assert_eq!(section_from_key("keymap"), SettingsSection::Keybindings);
    assert_eq!(section_from_key("plugins"), SettingsSection::Plugins);
    assert_eq!(section_from_key("data_sharing"), SettingsSection::DataSharing);
    assert_eq!(section_from_key("language"), SettingsSection::Language);
}

#[test]
fn section_breadcrumbs_follow_hierarchy() {
    assert_eq!(
        SettingsSection::Appearance.breadcrumb(),
        ("Appearance & Behavior", Some("Appearance"))
    );
    assert_eq!(
        SettingsSection::DataSharing.breadcrumb(),
        ("Appearance & Behavior", Some("Data Sharing"))
    );
    assert_eq!(SettingsSection::Database.breadcrumb(), ("Database", Some("General")));
    assert_eq!(SettingsSection::Plugins.breadcrumb(), ("Plugins", None));
}

#[test]
fn plugins_catalog_filters_native_engines_and_search_query() {
    let all = filter_plugins("", PluginsTab::Installed);
    assert_eq!(all.len(), 10);

    let engines = filter_plugins("", PluginsTab::NativeEngines);
    assert!(engines.iter().all(|p| p.is_engine));
    assert_eq!(engines.len(), 5);

    let pg = filter_plugins("postgres", PluginsTab::Installed);
    assert_eq!(pg.len(), 1);
    assert_eq!(pg[0].id, "pg-engine");
}

#[test]
fn nav_search_matches_labels_and_keywords() {
    assert!(nav_matches("theme", "Appearance", "theme dark light"));
    assert!(nav_matches("PLUG", "Plugins", "drivers"));
    assert!(!nav_matches("oracle", "Data Grid", "rows page size"));
}
