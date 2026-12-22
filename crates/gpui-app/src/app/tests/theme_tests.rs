use gpui_kit::component::ThemeMode;

use super::*;

#[test]
fn brand_theme_presets_deserialize_cleanly() {
    let light = build_light_theme_config();
    let dark = build_dark_theme_config();

    assert_eq!(light.name.as_ref(), "Islands Light");
    assert_eq!(light.mode, ThemeMode::Light);
    assert_eq!(light.colors.background.as_deref(), Some("#f9f9f9"));
    assert_eq!(light.colors.primary.as_deref(), Some("#2563eb"));
    assert_eq!(light.colors.sidebar.as_deref(), Some("#f3f3f3"));
    assert!(light.highlight.is_some());
    assert_eq!(light.font_family.as_deref(), Some("Inter"));
    assert_eq!(dark.mono_font_family.as_deref(), Some("Geist Mono"));
    assert_eq!((light.radius, light.radius_lg), (Some(4), Some(6)));

    assert_eq!(dark.name.as_ref(), "Islands Dark");
    assert_eq!(dark.mode, ThemeMode::Dark);
    assert_eq!(dark.colors.background.as_deref(), Some("#131313"));
    assert_eq!(dark.colors.sidebar.as_deref(), Some("#1b1b1b"));
    assert_eq!(dark.colors.popover.as_deref(), Some("#1f1f1f"));
    assert_eq!(dark.colors.success.as_deref(), Some("#10b981"));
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
    assert_eq!(driver_short_tag("MongoDB"), "Mongo");
    assert_eq!(driver_short_tag("Unknown"), "DB");
}

#[test]
fn ui_zoom_clamps_and_steps_cleanly() {
    assert_eq!(sanitize_ui_zoom(f32::NAN), DEFAULT_UI_ZOOM);
    assert_eq!(sanitize_ui_zoom(0.2), MIN_UI_ZOOM);
    assert_eq!(sanitize_ui_zoom(3.0), MAX_UI_ZOOM);
    assert_eq!(step_ui_zoom(1.0, UI_ZOOM_STEP), 1.1);
    assert_eq!(step_ui_zoom(1.1, UI_ZOOM_STEP), 1.2);
    assert_eq!(step_ui_zoom(1.0, -UI_ZOOM_STEP), 0.9);
    assert_eq!(step_ui_zoom(MAX_UI_ZOOM, UI_ZOOM_STEP), MAX_UI_ZOOM);
    assert_eq!(step_ui_zoom(MIN_UI_ZOOM, -UI_ZOOM_STEP), MIN_UI_ZOOM);
}
