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

fn pending_inputs(font: &str, tab: &str, page: &str) -> super::PendingInputs {
    let saved = super::Settings {
        editor_font_size: 14.0,
        tab_width: 4,
        page_size: 100,
        ..Default::default()
    };
    super::PendingInputs::against(
        &saved,
        Some((font.to_owned().into(), tab.to_owned().into())),
        Some(page.to_owned().into()),
    )
}

#[test]
fn footer_shows_done_when_inputs_are_missing_or_match_saved_values() {
    assert!(super::PendingInputs::against(&super::Settings::default(), None, None).is_empty());
    assert!(pending_inputs("14", "4", "100").is_empty());
    assert!(pending_inputs("14.0", " 4 ", "0100").is_empty());
}

#[test]
fn footer_shows_discard_and_apply_for_each_edited_field_including_invalid_input() {
    for (font, tab, page) in [
        ("15", "4", "100"),
        ("14", "2", "100"),
        ("14", "4", "200"),
        ("", "4", "100"),
        ("14", "no", "100"),
        ("14", "4", "100.5"),
    ] {
        assert!(!pending_inputs(font, tab, page).is_empty());
    }
}

#[test]
fn apply_validates_all_pending_fields_before_producing_one_update() {
    let error = pending_inputs("16", "2", "oops").validate().err().unwrap();
    assert_eq!(error, "Rows per page must be a whole number from 25 to 1000.");

    let (update, _) = pending_inputs("16", "2", "200").validate().unwrap().unwrap();
    let mut saved = super::Settings::default();
    update.apply(&mut saved);
    assert_eq!(
        (saved.editor_font_size, saved.tab_width, saved.page_size),
        (16.0, 2, 200)
    );
}
