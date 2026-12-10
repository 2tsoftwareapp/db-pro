use super::*;

#[test]
fn deserializing_legacy_settings_json_produces_safe_defaults() {
    let legacy_json = r#"{
        "theme": "light",
        "language": "vi",
        "default_connection_id": "conn-1",
        "page_size": 250
    }"#;

    let settings: Settings = serde_json::from_str(legacy_json).expect("legacy settings json must deserialize");

    assert_eq!(settings.theme, "light");
    assert_eq!(settings.language, "vi");
    assert_eq!(settings.default_connection_id.as_deref(), Some("conn-1"));
    assert_eq!(settings.page_size, 250);
    assert!(
        settings.confirm_destructive_queries,
        "confirm_destructive_queries must default to true"
    );
    assert!(
        settings.restore_tabs_on_startup,
        "restore_tabs_on_startup must default to true"
    );
    assert_eq!(settings.editor_font_size, 14.0);
    assert_eq!(settings.ui_zoom, 1.0);
    assert_eq!(settings.tab_width, 2);
    assert!(!settings.reduce_motion);
    assert!(settings.keybindings.is_empty());
    assert!(settings.pinned_tables.is_empty());
    assert!(settings.sidebar_table_filters.is_empty());
}

#[test]
fn settings_round_trips_extended_fields() {
    let mut settings = Settings {
        confirm_destructive_queries: false,
        restore_tabs_on_startup: false,
        editor_font_size: 16.5,
        ui_zoom: 1.2,
        tab_width: 4,
        reduce_motion: true,
        ..Settings::default()
    };
    settings.keybindings.insert("query.run".into(), "mod+enter".into());
    settings
        .pinned_tables
        .insert("conn-1".into(), vec!["public.orders".into()]);
    settings.sidebar_table_filters.insert(
        "conn-1".into(),
        SidebarTableNameFilter {
            include: vec!["ord*".into()],
            exclude: vec!["*_bak".into()],
        },
    );

    let encoded = serde_json::to_string(&settings).expect("serialize settings");
    let decoded: Settings = serde_json::from_str(&encoded).expect("deserialize settings");

    assert_eq!(decoded, settings);
}
