//! DB Pro brand theme presets ("Islands Light" & "Islands Dark") and visual tokens.

use std::rc::Rc;

use db_pro_core::domain::history::Settings;
use gpui_kit::base::{set_reduce_motion_preference, ReduceMotionPreference};
use gpui_kit::component::{Theme, ThemeConfig, ThemeMode};
use gpui_kit::{hsla, px, rgb, App, Hsla, Window};

use super::workspace_section::WorkspaceSection;

pub(crate) const DEFAULT_UI_ZOOM: f32 = 1.0;
pub(crate) const MIN_UI_ZOOM: f32 = 0.75;
pub(crate) const MAX_UI_ZOOM: f32 = 1.5;
pub(crate) const UI_ZOOM_STEP: f32 = 0.1;

const BASE_UI_FONT_SIZE: f32 = db_pro_design_tokens::FONT_SIZE_BODY_SM;
const BASE_MONO_FONT_SIZE: f32 = db_pro_design_tokens::FONT_SIZE_MONO_UI;
const ZOOM_ENV_VAR: &str = "DB_PRO_GPUI_ZOOM";

const LIGHT_THEME_JSON: &str = r##"{
  "is_default": true,
  "name": "Islands Light",
  "mode": "light",
  "font.size": 14.0,
  "mono_font.size": 13.0,
  "radius": 6,
  "radius.lg": 10,
  "colors": {
    "background": "#eaecf0",
    "foreground": "#1b1d22",
    "muted.background": "#e4e7ec",
    "muted.foreground": "#667085",
    "border": "#d6dae2",
    "input.border": "#cfd5df",
    "ring": "#3574f0",
    "primary.background": "#3574f0",
    "primary.hover.background": "#2864db",
    "primary.active.background": "#1f54bf",
    "primary.foreground": "#ffffff",
    "secondary.background": "#f3f4f7",
    "secondary.hover.background": "#e8ebf0",
    "secondary.active.background": "#dce0e8",
    "secondary.foreground": "#1b1d22",
    "accent.background": "#e5e9f2",
    "accent.foreground": "#1b1d22",
    "popover.background": "#ffffff",
    "popover.foreground": "#1b1d22",
    "group_box.background": "#ffffff",
    "group_box.foreground": "#1b1d22",
    "group_box.title.foreground": "#4b5563",
    "list.background": "#ffffff",
    "list.even.background": "#fafafa",
    "list.head.background": "#f4f5f7",
    "list.hover.background": "#f1f4f9",
    "list.active.background": "#e6f0ff",
    "list.active.border": "#3574f0",
    "list.highlight.foreground": "#3574f0",
    "table.background": "#ffffff",
    "table.even.background": "#fafafa",
    "table.head.background": "#f4f5f7",
    "table.head.foreground": "#4b5563",
    "table.hover.background": "#f1f4f9",
    "table.active.background": "#e6f0ff",
    "table.active.border": "#3574f0",
    "table.row.border": "#eaecf0",
    "sidebar.background": "#ffffff",
    "sidebar.foreground": "#1b1d22",
    "sidebar.border": "#d6dae2",
    "sidebar.accent.background": "#e8edf5",
    "sidebar.accent.foreground": "#1b1d22",
    "sidebar.primary.background": "#3574f0",
    "sidebar.primary.foreground": "#ffffff",
    "title_bar.background": "#eaecf0",
    "title_bar.border": "#eaecf0",
    "status_bar.background": "#eaecf0",
    "status_bar.border": "#eaecf0",
    "tab_bar.background": "#eaecf0",
    "tab_bar.segmented.background": "#dfe3ea",
    "tab.background": "#00000000",
    "tab.foreground": "#525866",
    "tab.active.background": "#ffffff",
    "tab.active.foreground": "#1b1d22",
    "accordion.background": "#ffffff",
    "selection.background": "#3574f0",
    "caret": "#3574f0",
    "success.background": "#15803d",
    "success.foreground": "#ffffff",
    "warning.background": "#b45309",
    "warning.foreground": "#ffffff",
    "danger.background": "#b91c1c",
    "danger.foreground": "#ffffff",
    "info.background": "#0284c7",
    "info.foreground": "#ffffff",
    "link": "#3574f0",
    "link.hover": "#2864db",
    "link.active": "#1f54bf",
    "chart.1": "#3574f0",
    "chart.2": "#0ea5e9",
    "chart.3": "#10a37f",
    "chart.4": "#f59e0b",
    "chart.5": "#6366f1",
    "chart.grid": "#e5e5e5",
    "base.blue": "#3574f0",
    "base.green": "#15803d",
    "base.yellow": "#b45309",
    "base.red": "#b91c1c",
    "base.cyan": "#0284c7",
    "base.magenta": "#7c3aed"
  },
  "highlight": {
    "editor.foreground": "#1b1d22",
    "editor.background": "#ffffff",
    "editor.active_line.background": "#f4f7fb",
    "editor.line_number": "#94a3b8",
    "editor.active_line_number": "#1b1d22",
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
      "variable": { "color": "#1b1d22" },
      "property": { "color": "#334155" }
    }
  }
}"##;

const DARK_THEME_JSON: &str = r##"{
  "is_default": true,
  "name": "Islands Dark",
  "mode": "dark",
  "font.size": 14.0,
  "mono_font.size": 13.0,
  "radius": 6,
  "radius.lg": 10,
  "colors": {
    "background": "#23252a",
    "foreground": "#dfe1e5",
    "muted.background": "#26282e",
    "muted.foreground": "#868a91",
    "border": "#2f3137",
    "input.border": "#363840",
    "ring": "#3574f0",
    "primary.background": "#3574f0",
    "primary.hover.background": "#4682f5",
    "primary.active.background": "#2b63d9",
    "primary.foreground": "#ffffff",
    "secondary.background": "#27292e",
    "secondary.hover.background": "#30333a",
    "secondary.active.background": "#222429",
    "secondary.foreground": "#dfe1e5",
    "accent.background": "#32353d",
    "accent.foreground": "#dfe1e5",
    "popover.background": "#26282e",
    "popover.foreground": "#dfe1e5",
    "group_box.background": "#191a1e",
    "group_box.foreground": "#dfe1e5",
    "group_box.title.foreground": "#868a91",
    "list.background": "#191a1e",
    "list.even.background": "#1c1d22",
    "list.head.background": "#1d1e23",
    "list.hover.background": "#282a31",
    "list.active.background": "#2b2e37",
    "list.active.border": "#3574f0",
    "list.highlight.foreground": "#548af7",
    "table.background": "#191a1e",
    "table.even.background": "#1c1d22",
    "table.head.background": "#1d1e23",
    "table.head.foreground": "#868a91",
    "table.hover.background": "#282a31",
    "table.active.background": "#2b2e37",
    "table.active.border": "#3574f0",
    "table.row.border": "#26282e",
    "sidebar.background": "#191a1e",
    "sidebar.foreground": "#dfe1e5",
    "sidebar.border": "#2f3137",
    "sidebar.accent.background": "#2b2e37",
    "sidebar.accent.foreground": "#dfe1e5",
    "sidebar.primary.background": "#3574f0",
    "sidebar.primary.foreground": "#ffffff",
    "title_bar.background": "#23252a",
    "title_bar.border": "#23252a",
    "status_bar.background": "#23252a",
    "status_bar.border": "#23252a",
    "tab_bar.background": "#23252a",
    "tab_bar.segmented.background": "#2b2d34",
    "tab.background": "#00000000",
    "tab.foreground": "#868a91",
    "tab.active.background": "#191a1e",
    "tab.active.foreground": "#dfe1e5",
    "accordion.background": "#191a1e",
    "selection.background": "#3574f0",
    "caret": "#548af7",
    "success.background": "#10a37f",
    "success.foreground": "#ffffff",
    "warning.background": "#eab308",
    "warning.foreground": "#191a1e",
    "danger.background": "#dc2626",
    "danger.foreground": "#ffffff",
    "info.background": "#38bdf8",
    "info.foreground": "#191a1e",
    "link": "#548af7",
    "link.hover": "#7ba5fa",
    "link.active": "#3574f0",
    "chart.1": "#548af7",
    "chart.2": "#10a37f",
    "chart.3": "#f59e0b",
    "chart.4": "#a78bfa",
    "chart.5": "#f472b6",
    "chart.grid": "#2f3137",
    "base.blue": "#548af7",
    "base.green": "#10a37f",
    "base.yellow": "#eab308",
    "base.red": "#f87171",
    "base.cyan": "#38bdf8",
    "base.magenta": "#c084fc"
  },
  "highlight": {
    "editor.foreground": "#dfe1e5",
    "editor.background": "#191a1e",
    "editor.active_line.background": "#23252b",
    "editor.line_number": "#5c606a",
    "editor.active_line_number": "#dfe1e5",
    "editor.invisible": "#5c606a66",
    "conflict": "#f87171",
    "created": "#10a37f",
    "deleted": "#f87171",
    "hidden": "#868a91",
    "hint": "#c084fc",
    "modified": "#eab308",
    "predictive": "#5c606a",
    "warning": "#eab308",
    "syntax": {
      "keyword": { "color": "#cf8e6d" },
      "function": { "color": "#56a8f5" },
      "type": { "color": "#c77dbb" },
      "string": { "color": "#6aab73" },
      "number": { "color": "#2aacb8" },
      "boolean": { "color": "#cf8e6d" },
      "comment": { "color": "#7a7e85", "font_style": "italic" },
      "comment.doc": { "color": "#7a7e85", "font_style": "italic" },
      "variable": { "color": "#bcbec4" },
      "property": { "color": "#c77dbb" }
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

#[allow(dead_code)]
pub(crate) fn environment_badge_color(environment: &str, theme: &Theme) -> Hsla {
    match environment.trim().to_ascii_lowercase().as_str() {
        "production" => theme.danger,
        "staging" => theme.warning,
        "development" => theme.success,
        _ => theme.muted_foreground,
    }
}

/// Semantic palette tokens for the floating Islands shell (Dark & Light).
#[derive(Clone, Copy)]
pub(crate) struct IslandsPalette {
    pub(crate) shell_bg: Hsla,
    pub(crate) island_bg: Hsla,
    pub(crate) island_border: Hsla,
    pub(crate) button_bg: Hsla,
    pub(crate) button_hover_bg: Hsla,
    pub(crate) button_border: Hsla,
    pub(crate) focus_ring: Hsla,
    pub(crate) badge_teal: Hsla,
    pub(crate) active_pill_bg: Hsla,
    pub(crate) tree_selected_bg: Hsla,
    pub(crate) tour_bg: Hsla,
    pub(crate) tour_border: Hsla,
    pub(crate) tour_title: Hsla,
    pub(crate) tour_body: Hsla,
    pub(crate) tour_art_tint: Hsla,
}

pub(crate) fn islands_palette(theme: &Theme) -> IslandsPalette {
    if theme.is_dark() {
        IslandsPalette {
            shell_bg: rgb(0x23252a).into(),
            island_bg: rgb(0x191a1e).into(),
            island_border: rgb(0x2f3137).into(),
            button_bg: rgb(0x26282e).into(),
            button_hover_bg: rgb(0x30333b).into(),
            button_border: rgb(0x353841).into(),
            focus_ring: rgb(0x3574f0).into(),
            badge_teal: rgb(0x2d9c9c).into(),
            active_pill_bg: rgb(0x33363f).into(),
            tree_selected_bg: rgb(0x2b2e37).into(),
            tour_bg: rgb(0x2c264c).into(),
            tour_border: rgb(0x463d78).into(),
            tour_title: rgb(0xffffff).into(),
            tour_body: rgb(0xc8c3e0).into(),
            tour_art_tint: hsla(0.70, 0.35, 0.85, 0.16),
        }
    } else {
        IslandsPalette {
            shell_bg: rgb(0xeaecf0).into(),
            island_bg: rgb(0xffffff).into(),
            island_border: rgb(0xd6dae2).into(),
            button_bg: rgb(0xf4f5f8).into(),
            button_hover_bg: rgb(0xe9ecf2).into(),
            button_border: rgb(0xdce0e8).into(),
            focus_ring: rgb(0x3574f0).into(),
            badge_teal: rgb(0x258c8c).into(),
            active_pill_bg: rgb(0xdce1eb).into(),
            tree_selected_bg: rgb(0xe9eef7).into(),
            tour_bg: rgb(0xeeebfa).into(),
            tour_border: rgb(0xc9c0ec).into(),
            tour_title: rgb(0x231d47).into(),
            tour_body: rgb(0x4b4470).into(),
            tour_art_tint: hsla(0.70, 0.45, 0.45, 0.14),
        }
    }
}

#[cfg(test)]
#[path = "tests/theme_tests.rs"]
mod tests;
