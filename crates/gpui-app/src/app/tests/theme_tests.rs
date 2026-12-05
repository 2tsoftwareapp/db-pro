use gpui_kit::component::ThemeMode;

use super::*;

#[test]
fn brand_theme_presets_deserialize_cleanly() {
    let light = build_light_theme_config();
    let dark = build_dark_theme_config();

    assert_eq!(light.name.as_ref(), "Crisp Studio");
    assert_eq!(light.mode, ThemeMode::Light);
    assert_eq!(light.colors.background.as_deref(), Some("#f8f8f8"));
    assert_eq!(light.colors.primary.as_deref(), Some("#006fcc"));
    assert_eq!(light.colors.sidebar.as_deref(), Some("#f3f3f3"));
    assert!(light.highlight.is_some());

    assert_eq!(dark.name.as_ref(), "DBX Charcoal");
    assert_eq!(dark.mode, ThemeMode::Dark);
    assert_eq!(dark.colors.background.as_deref(), Some("#212121"));
    assert_eq!(dark.colors.sidebar.as_deref(), Some("#171717"));
    assert_eq!(dark.colors.popover.as_deref(), Some("#2f2f2f"));
    assert_eq!(dark.colors.success.as_deref(), Some("#10a37f"));
    assert!(dark.highlight.is_some());
}

#[test]
fn driver_short_tags_cover_all_supported_engines() {
    assert_eq!(driver_short_tag("PostgreSQL"), "PG");
    assert_eq!(driver_short_tag("postgres"), "PG");
    assert_eq!(driver_short_tag("SQLite"), "SQLite");
    assert_eq!(driver_short_tag("MySQL"), "MySQL");
    assert_eq!(driver_short_tag("SQL Server"), "MSSQL");
    assert_eq!(driver_short_tag("Oracle"), "ORA");
    assert_eq!(driver_short_tag("Unknown"), "DB");
}
