//! DB Pro brand theme presets ("Crisp Studio" Light & "DBX Charcoal" Dark) and visual tokens.

use std::rc::Rc;

use db_pro_core::domain::history::Settings;
use gpui_kit::base::{set_reduce_motion_preference, ReduceMotionPreference};
use gpui_kit::component::{Theme, ThemeConfig, ThemeMode};
use gpui_kit::{px, App, Hsla, Window};

use super::workspace_section::WorkspaceSection;

pub(crate) const DEFAULT_UI_ZOOM: f32 = 1.0;
pub(crate) const MIN_UI_ZOOM: f32 = 0.75;
pub(crate) const MAX_UI_ZOOM: f32 = 1.5;
pub(crate) const UI_ZOOM_STEP: f32 = 0.1;

const BASE_UI_FONT_SIZE: f32 = 14.0;
const BASE_MONO_FONT_SIZE: f32 = 13.0;
const ZOOM_ENV_VAR: &str = "DB_PRO_GPUI_ZOOM";

const LIGHT_THEME_JSON: &str = r##"{
  "is_default": true,
  "name": "Crisp Studio",
  "mode": "light",
  "font.size": 14.0,
  "mono_font.size": 13.0,
  "radius": 6,
  "radius.lg": 8,
  "colors": {
    "background": "#f8f8f8",
    "foreground": "#1a1c1f",
    "muted.background": "#eceef2",
    "muted.foreground": "#646464",
    "border": "#e5e5e5",
    "input.border": "#dcdedf",
    "ring": "#006fcc",
    "primary.background": "#006fcc",
    "primary.hover.background": "#005fa8",
    "primary.active.background": "#004e8c",
    "primary.foreground": "#ffffff",
    "secondary.background": "#eceef2",
    "secondary.hover.background": "#e2e5eb",
    "secondary.active.background": "#d6dae2",
    "secondary.foreground": "#1a1c1f",
    "accent.background": "#e8ecf2",
    "accent.foreground": "#1a1c1f",
    "popover.background": "#ffffff",
    "popover.foreground": "#1a1c1f",
    "group_box.background": "#ffffff",
    "group_box.foreground": "#1a1c1f",
    "group_box.title.foreground": "#4b5563",
    "list.background": "#ffffff",
    "list.even.background": "#fafafa",
    "list.head.background": "#f3f4f6",
    "list.hover.background": "#f1f5f9",
    "list.active.background": "#e6f2ff",
    "list.active.border": "#006fcc",
    "list.highlight.foreground": "#006fcc",
    "table.background": "#ffffff",
    "table.even.background": "#fafafa",
    "table.head.background": "#f3f4f6",
    "table.head.foreground": "#4b5563",
    "table.hover.background": "#f1f5f9",
    "table.active.background": "#e6f2ff",
    "table.active.border": "#006fcc",
    "table.row.border": "#ededed",
    "sidebar.background": "#f3f3f3",
    "sidebar.foreground": "#1a1c1f",
    "sidebar.border": "#e5e5e5",
    "sidebar.accent.background": "#e5e9f0",
    "sidebar.accent.foreground": "#1a1c1f",
    "sidebar.primary.background": "#006fcc",
    "sidebar.primary.foreground": "#ffffff",
    "title_bar.background": "#f3f3f3",
    "title_bar.border": "#e5e5e5",
    "status_bar.background": "#f3f3f3",
    "status_bar.border": "#e5e5e5",
    "tab_bar.background": "#f3f3f3",
    "tab_bar.segmented.background": "#e8eaee",
    "tab.background": "#00000000",
    "tab.foreground": "#525866",
    "tab.active.background": "#ffffff",
    "tab.active.foreground": "#1a1c1f",
    "accordion.background": "#ffffff",
    "selection.background": "#006fcc",
    "caret": "#006fcc",
    "success.background": "#15803d",
    "success.foreground": "#ffffff",
    "warning.background": "#b45309",
    "warning.foreground": "#ffffff",
    "danger.background": "#b91c1c",
    "danger.foreground": "#ffffff",
    "info.background": "#0284c7",
    "info.foreground": "#ffffff",
    "link": "#006fcc",
    "link.hover": "#005fa8",
    "link.active": "#004e8c",
    "chart.1": "#006fcc",
    "chart.2": "#0ea5e9",
    "chart.3": "#10a37f",
    "chart.4": "#f59e0b",
    "chart.5": "#6366f1",
    "chart.grid": "#e5e5e5",
    "base.blue": "#006fcc",
    "base.green": "#15803d",
    "base.yellow": "#b45309",
    "base.red": "#b91c1c",
    "base.cyan": "#0284c7",
    "base.magenta": "#7c3aed"
  },
  "highlight": {
    "editor.foreground": "#1a1c1f",
    "editor.background": "#ffffff",
    "editor.active_line.background": "#f4f7fb",
    "editor.line_number": "#94a3b8",
    "editor.active_line_number": "#1a1c1f",
    "editor.invisible": "#94a3b866",
    "conflict": "#b91c1c",
    "created": "#15803d",
    "deleted": "#b91c1c",
    "hidden": "#64748b",
    "hint": "#7c3aed",
    "modified": "#b45309",
    "predictive": "#94a3b8",
    "warning": "#b45309",
    "syntax": {
      "keyword": { "color": "#0057b8" },
      "function": { "color": "#0f766e" },
      "type": { "color": "#6d28d9" },
      "string": { "color": "#15803d" },
      "number": { "color": "#b45309" },
      "boolean": { "color": "#b91c1c" },
      "comment": { "color": "#64748b", "font_style": "italic" },
      "comment.doc": { "color": "#64748b", "font_style": "italic" },
      "variable": { "color": "#1a1c1f" },
      "property": { "color": "#334155" }
    }
  }
}"##;

const DARK_THEME_JSON: &str = r##"{
  "is_default": true,
  "name": "DBX Charcoal",
  "mode": "dark",
  "font.size": 14.0,
  "mono_font.size": 13.0,
  "radius": 6,
  "radius.lg": 8,
  "colors": {
    "background": "#212121",
    "foreground": "#ececec",
    "muted.background": "#2a2b30",
    "muted.foreground": "#9ca3af",
    "border": "#383a40",
    "input.border": "#383a40",
    "ring": "#2f81f7",
    "primary.background": "#2f81f7",
    "primary.hover.background": "#3b8ef8",
    "primary.active.background": "#1f6feb",
    "primary.foreground": "#ffffff",
    "secondary.background": "#2f3136",
    "secondary.hover.background": "#3a3d44",
    "secondary.active.background": "#26282c",
    "secondary.foreground": "#ececec",
    "accent.background": "#3b3e46",
    "accent.foreground": "#ececec",
    "popover.background": "#2f2f2f",
    "popover.foreground": "#ececec",
    "group_box.background": "#28292e",
    "group_box.foreground": "#ececec",
    "group_box.title.foreground": "#9ca3af",
    "list.background": "#28292e",
    "list.even.background": "#25262b",
    "list.head.background": "#1e1f23",
    "list.hover.background": "#32343a",
    "list.active.background": "#1f3a5f",
    "list.active.border": "#60a5fa",
    "list.highlight.foreground": "#60a5fa",
    "table.background": "#28292e",
    "table.even.background": "#25262b",
    "table.head.background": "#1e1f23",
    "table.head.foreground": "#9ca3af",
    "table.hover.background": "#32343a",
    "table.active.background": "#1f3a5f",
    "table.active.border": "#60a5fa",
    "table.row.border": "#2c2e33",
    "sidebar.background": "#171717",
    "sidebar.foreground": "#ececec",
    "sidebar.border": "#2c2e33",
    "sidebar.accent.background": "#28292e",
    "sidebar.accent.foreground": "#ececec",
    "sidebar.primary.background": "#2f81f7",
    "sidebar.primary.foreground": "#ffffff",
    "title_bar.background": "#171717",
    "title_bar.border": "#2c2e33",
    "status_bar.background": "#171717",
    "status_bar.border": "#2c2e33",
    "tab_bar.background": "#171717",
    "tab_bar.segmented.background": "#26272b",
    "tab.background": "#00000000",
    "tab.foreground": "#9ca3af",
    "tab.active.background": "#212121",
    "tab.active.foreground": "#ececec",
    "accordion.background": "#28292e",
    "selection.background": "#2f81f7",
    "caret": "#60a5fa",
    "success.background": "#10a37f",
    "success.foreground": "#ffffff",
    "warning.background": "#eab308",
    "warning.foreground": "#171717",
    "danger.background": "#dc2626",
    "danger.foreground": "#ffffff",
    "info.background": "#38bdf8",
    "info.foreground": "#171717",
    "link": "#60a5fa",
    "link.hover": "#93c5fd",
    "link.active": "#3b82f6",
    "chart.1": "#60a5fa",
    "chart.2": "#10a37f",
    "chart.3": "#f59e0b",
    "chart.4": "#a78bfa",
    "chart.5": "#f472b6",
    "chart.grid": "#383a40",
    "base.blue": "#60a5fa",
    "base.green": "#10a37f",
    "base.yellow": "#eab308",
    "base.red": "#f87171",
    "base.cyan": "#38bdf8",
    "base.magenta": "#c084fc"
  },
  "highlight": {
    "editor.foreground": "#e2e4e9",
    "editor.background": "#1c1d20",
    "editor.active_line.background": "#25272c",
    "editor.line_number": "#6b7280",
    "editor.active_line_number": "#e2e4e9",
    "editor.invisible": "#6b728066",
    "conflict": "#f87171",
    "created": "#10a37f",
    "deleted": "#f87171",
    "hidden": "#9ca3af",
    "hint": "#c084fc",
    "modified": "#eab308",
    "predictive": "#6b7280",
    "warning": "#eab308",
    "syntax": {
      "keyword": { "color": "#7cb3ff" },
      "function": { "color": "#34d399" },
      "type": { "color": "#c084fc" },
      "string": { "color": "#86efac" },
      "number": { "color": "#fbbf24" },
      "boolean": { "color": "#f87171" },
      "comment": { "color": "#8b949e", "font_style": "italic" },
      "comment.doc": { "color": "#8b949e", "font_style": "italic" },
      "variable": { "color": "#e2e4e9" },
      "property": { "color": "#cbd5e1" }
    }
  }
}"##;

pub(crate) fn build_light_theme_config() -> ThemeConfig {
    serde_json::from_str::<ThemeConfig>(LIGHT_THEME_JSON).expect("valid DB Pro light theme JSON")
}

pub(crate) fn build_dark_theme_config() -> ThemeConfig {
    serde_json::from_str::<ThemeConfig>(DARK_THEME_JSON).expect("valid DB Pro dark theme JSON")
}

pub(crate) fn sanitize_ui_zoom(zoom: f32) -> f32 {
    if !zoom.is_finite() {
        return DEFAULT_UI_ZOOM;
    }
    ((zoom * 100.0).round() / 100.0).clamp(MIN_UI_ZOOM, MAX_UI_ZOOM)
}

pub(crate) fn step_ui_zoom(current: f32, delta: f32) -> f32 {
    sanitize_ui_zoom(sanitize_ui_zoom(current) + delta)
}

pub(crate) fn resolve_ui_zoom(stored_zoom: f32) -> f32 {
    std::env::var(ZOOM_ENV_VAR)
        .ok()
        .and_then(|raw| raw.trim().parse::<f32>().ok())
        .map(sanitize_ui_zoom)
        .unwrap_or_else(|| sanitize_ui_zoom(stored_zoom))
}

pub(crate) fn apply_ui_zoom(zoom: f32, window: Option<&mut Window>, cx: &mut App) -> f32 {
    let zoom = sanitize_ui_zoom(zoom);
    let font_size = px((BASE_UI_FONT_SIZE * zoom).clamp(10.0, 24.0));
    let mono_font_size = px((BASE_MONO_FONT_SIZE * zoom).clamp(9.5, 22.0));
    Theme::update(cx, |theme| {
        theme.font_size = font_size;
        theme.mono_font_size = mono_font_size;
    });
    if let Some(window) = window {
        window.set_rem_size(font_size);
        window.refresh();
    }
    zoom
}

/// Installs DB Pro Light ("Crisp Studio") and Dark ("DBX Charcoal") presets,
/// applies the configured mode, and syncs the GPUI Base reduce-motion preference.
pub(crate) fn install_brand_themes(settings: &Settings, cx: &mut App) {
    let light = Rc::new(build_light_theme_config());
    let dark = Rc::new(build_dark_theme_config());
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    let theme_name = std::env::var("DB_PRO_GPUI_THEME").unwrap_or_else(|_| settings.theme.clone());
    apply_theme_preference(&theme_name, None, cx);
    apply_ui_zoom(resolve_ui_zoom(settings.ui_zoom), None, cx);
    apply_reduce_motion(settings.reduce_motion, cx);
}

pub(crate) fn apply_theme_preference(theme_name: &str, mut window: Option<&mut Window>, cx: &mut App) {
    match theme_name.trim().to_ascii_lowercase().as_str() {
        "light" => Theme::change(ThemeMode::Light, window.as_deref_mut(), cx),
        "system" => Theme::sync_system_appearance(window.as_deref_mut(), cx),
        _ => Theme::change(ThemeMode::Dark, window.as_deref_mut(), cx),
    }
    let zoom = super::preferences::current_ui_zoom(cx);
    apply_ui_zoom(zoom, window, cx);
}

pub(crate) fn apply_reduce_motion(reduce_motion: bool, cx: &mut App) {
    let preference = if reduce_motion {
        ReduceMotionPreference::Reduce
    } else {
        ReduceMotionPreference::System
    };
    set_reduce_motion_preference(preference, cx);
}

pub(crate) fn driver_short_tag(driver: &str) -> &'static str {
    match driver.trim().to_ascii_lowercase().as_str() {
        "postgres" | "postgresql" => "PG",
        "sqlite" | "sqlite3" => "SQLite",
        "mysql" => "MySQL",
        "sql server" | "sqlserver" => "MSSQL",
        "oracle" => "ORA",
        "mongodb" => "Mongo",
        _ => "DB",
    }
}

pub(crate) fn driver_accent_color(driver: &str, theme: &Theme) -> Hsla {
    match driver.trim().to_ascii_lowercase().as_str() {
        "postgres" | "postgresql" => theme.primary,
        "sqlite" | "sqlite3" => theme.info,
        "mysql" => theme.warning,
        "sql server" | "sqlserver" => theme.danger,
        "oracle" => theme.danger,
        "mongodb" => theme.success,
        _ => theme.muted_foreground,
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ObjectKindToken {
    Table,
    View,
    Function,
    Trigger,
    Column,
    Index,
    PrimaryKey,
    ForeignKey,
}

pub(crate) fn object_kind_color(kind: ObjectKindToken, theme: &Theme) -> Hsla {
    match kind {
        ObjectKindToken::Table => theme.blue,
        ObjectKindToken::View => theme.cyan,
        ObjectKindToken::Function => theme.warning,
        ObjectKindToken::Trigger => theme.red,
        ObjectKindToken::Column => theme.blue.opacity(0.7),
        ObjectKindToken::Index => theme.magenta,
        ObjectKindToken::PrimaryKey => theme.yellow,
        ObjectKindToken::ForeignKey => theme.green,
    }
}


/// Icon color for an activity-rail section: one hue per section so the rail reads at a
/// glance. Hues repeat only across the work and infrastructure halves.
pub(super) fn rail_icon_color(section: WorkspaceSection, theme: &Theme) -> Hsla {
    use WorkspaceSection as S;
    match section {
        S::Query | S::Server => theme.blue,
        S::Builder | S::Objects => theme.cyan,
        S::Compare | S::Backup => theme.yellow,
        S::Data | S::Monitoring => theme.green,
        S::Files => theme.warning,
        S::Agent => theme.magenta,
        S::Tasks | S::Security => theme.red,
        S::Settings => theme.muted_foreground,
    }
}

pub(crate) fn environment_badge_color(environment: &str, theme: &Theme) -> Hsla {
    match environment.trim().to_ascii_lowercase().as_str() {
        "production" => theme.danger,
        "staging" => theme.warning,
        "development" => theme.success,
        _ => theme.muted_foreground,
    }
}

#[cfg(test)]
#[path = "tests/theme_tests.rs"]
mod tests;
