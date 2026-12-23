//! DB Pro brand theme presets ("Islands Light" & "Islands Dark") and visual tokens.

use std::rc::Rc;

use db_pro_core::domain::history::Settings;
use gpui_kit::base::{set_reduce_motion_preference, ReduceMotionPreference};
use std::borrow::Cow;

use gpui_kit::component::{Theme, ThemeConfig, ThemeMode};
use gpui_kit::{px, App, Hsla, Window};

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
  "font.family": "Inter",
  "font.size": 14.0,
  "mono_font.family": "Geist Mono",
  "mono_font.size": 13.0,
  "radius": 4,
  "radius.lg": 6,
  "colors": {
    "overlay": "#00000073",
    "background": "#f9f9f9",
    "foreground": "#1b1b1b",
    "muted.background": "#e8e8e8",
    "muted.foreground": "#474747",
    "border": "#c6c6c6",
    "input.border": "#c6c6c6",
    "ring": "#2563eb",
    "primary.background": "#2563eb",
    "primary.hover.background": "#1d4ed8",
    "primary.active.background": "#1e40af",
    "primary.foreground": "#ffffff",
    "secondary.background": "#eeeeee",
    "secondary.hover.background": "#e8e8e8",
    "secondary.active.background": "#e2e2e2",
    "secondary.foreground": "#1b1b1b",
    "accent.background": "#e8e8e8",
    "accent.foreground": "#1b1b1b",
    "popover.background": "#ffffff",
    "popover.foreground": "#1b1b1b",
    "group_box.background": "#ffffff",
    "group_box.foreground": "#1b1b1b",
    "group_box.title.foreground": "#5e5e5e",
    "list.background": "#ffffff",
    "list.even.background": "#fafafa",
    "list.head.background": "#f3f3f3",
    "list.hover.background": "#eeeeee",
    "list.active.background": "#dbeafe",
    "list.active.border": "#2563eb",
    "list.highlight.foreground": "#2563eb",
    "table.background": "#ffffff",
    "table.even.background": "#fafafa",
    "table.head.background": "#f3f3f3",
    "table.head.foreground": "#5e5e5e",
    "table.hover.background": "#eeeeee",
    "table.active.background": "#dbeafe",
    "table.active.border": "#2563eb",
    "table.row.border": "#eeeeee",
    "sidebar.background": "#f3f3f3",
    "sidebar.foreground": "#1b1b1b",
    "sidebar.border": "#dadada",
    "sidebar.accent.background": "#e8e8e8",
    "sidebar.accent.foreground": "#1b1b1b",
    "sidebar.primary.background": "#2563eb",
    "sidebar.primary.foreground": "#ffffff",
    "title_bar.background": "#ffffff",
    "title_bar.border": "#f3f3f3",
    "status_bar.background": "#f3f3f3",
    "status_bar.border": "#f3f3f3",
    "tab_bar.background": "#f3f3f3",
    "tab_bar.segmented.background": "#e8e8e8",
    "tab.background": "#00000000",
    "tab.foreground": "#5e5e5e",
    "tab.active.background": "#ffffff",
    "tab.active.foreground": "#1b1b1b",
    "accordion.background": "#ffffff",
    "selection.background": "#2563eb",
    "caret": "#2563eb",
    "success.background": "#15803d",
    "success.foreground": "#ffffff",
    "warning.background": "#b45309",
    "warning.foreground": "#ffffff",
    "danger.background": "#b91c1c",
    "danger.foreground": "#ffffff",
    "info.background": "#0284c7",
    "info.foreground": "#ffffff",
    "link": "#2563eb",
    "link.hover": "#1d4ed8",
    "link.active": "#2563eb",
    "chart.1": "#2563eb",
    "chart.2": "#0ea5e9",
    "chart.3": "#10a37f",
    "chart.4": "#f59e0b",
    "chart.5": "#6366f1",
    "chart.grid": "#dadada",
    "base.blue": "#2563eb",
    "base.green": "#15803d",
    "base.yellow": "#b45309",
    "base.red": "#b91c1c",
    "base.cyan": "#0284c7",
    "base.magenta": "#7c3aed"
  },
  "highlight": {
    "editor.foreground": "#1b1b1b",
    "editor.background": "#ffffff",
    "editor.active_line.background": "#f3f3f3",
    "editor.line_number": "#8a8a8a",
    "editor.active_line_number": "#1b1b1b",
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
      "keyword": { "color": "#7c3aed" },
      "function": { "color": "#2563eb" },
      "type": { "color": "#0f766e" },
      "string": { "color": "#047857" },
      "number": { "color": "#b45309" },
      "boolean": { "color": "#7c3aed" },
      "comment": { "color": "#6b7280", "font_style": "italic" },
      "comment.doc": { "color": "#6b7280", "font_style": "italic" },
      "variable": { "color": "#1b1b1b" },
      "property": { "color": "#0f766e" }
    }
  }
}"##;

const DARK_THEME_JSON: &str = r##"{
  "is_default": true,
  "name": "Islands Dark",
  "mode": "dark",
  "font.family": "Inter",
  "font.size": 14.0,
  "mono_font.family": "Geist Mono",
  "mono_font.size": 13.0,
  "radius": 4,
  "radius.lg": 6,
  "colors": {
    "overlay": "#0000008c",
    "background": "#131313",
    "foreground": "#e2e2e2",
    "muted.background": "#2a2a2a",
    "muted.foreground": "#c6c6c6",
    "border": "#474747",
    "input.border": "#474747",
    "ring": "#2563eb",
    "primary.background": "#2563eb",
    "primary.hover.background": "#3b82f6",
    "primary.active.background": "#1d4ed8",
    "primary.foreground": "#ffffff",
    "secondary.background": "#1f1f1f",
    "secondary.hover.background": "#353535",
    "secondary.active.background": "#232323",
    "secondary.foreground": "#e2e2e2",
    "accent.background": "#353535",
    "accent.foreground": "#e2e2e2",
    "popover.background": "#1f1f1f",
    "popover.foreground": "#e2e2e2",
    "group_box.background": "#1b1b1b",
    "group_box.foreground": "#e2e2e2",
    "group_box.title.foreground": "#9a9a9a",
    "list.background": "#1b1b1b",
    "list.even.background": "#1e1e1e",
    "list.head.background": "#1f1f1f",
    "list.hover.background": "#262626",
    "list.active.background": "#1e2c4a",
    "list.active.border": "#2563eb",
    "list.highlight.foreground": "#60a5fa",
    "table.background": "#1b1b1b",
    "table.even.background": "#1e1e1e",
    "table.head.background": "#1f1f1f",
    "table.head.foreground": "#9a9a9a",
    "table.hover.background": "#262626",
    "table.active.background": "#1e2c4a",
    "table.active.border": "#2563eb",
    "table.row.border": "#2a2a2a",
    "sidebar.background": "#1b1b1b",
    "sidebar.foreground": "#e2e2e2",
    "sidebar.border": "#333333",
    "sidebar.accent.background": "#353535",
    "sidebar.accent.foreground": "#e2e2e2",
    "sidebar.primary.background": "#2563eb",
    "sidebar.primary.foreground": "#ffffff",
    "title_bar.background": "#1b1b1b",
    "title_bar.border": "#131313",
    "status_bar.background": "#131313",
    "status_bar.border": "#131313",
    "tab_bar.background": "#131313",
    "tab_bar.segmented.background": "#2a2a2a",
    "tab.background": "#00000000",
    "tab.foreground": "#9a9a9a",
    "tab.active.background": "#1b1b1b",
    "tab.active.foreground": "#e2e2e2",
    "accordion.background": "#1b1b1b",
    "selection.background": "#2563eb",
    "caret": "#60a5fa",
    "success.background": "#10b981",
    "success.foreground": "#0e0e0e",
    "warning.background": "#f59e0b",
    "warning.foreground": "#0e0e0e",
    "danger.background": "#dc2626",
    "danger.foreground": "#ffffff",
    "info.background": "#60a5fa",
    "info.foreground": "#0e0e0e",
    "link": "#60a5fa",
    "link.hover": "#93c5fd",
    "link.active": "#2563eb",
    "chart.1": "#60a5fa",
    "chart.2": "#10b981",
    "chart.3": "#f59e0b",
    "chart.4": "#a78bfa",
    "chart.5": "#f472b6",
    "chart.grid": "#333333",
    "base.blue": "#60a5fa",
    "base.green": "#10b981",
    "base.yellow": "#f59e0b",
    "base.red": "#f87171",
    "base.cyan": "#22d3ee",
    "base.magenta": "#a78bfa"
  },
  "highlight": {
    "editor.foreground": "#e2e2e2",
    "editor.background": "#0e0e0e",
    "editor.active_line.background": "#1b1b1b",
    "editor.line_number": "#6b6b6b",
    "editor.active_line_number": "#e2e2e2",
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
      "keyword": { "color": "#c084fc" },
      "function": { "color": "#60a5fa" },
      "type": { "color": "#22d3ee" },
      "string": { "color": "#34d399" },
      "number": { "color": "#fbbf24" },
      "boolean": { "color": "#c084fc" },
      "comment": { "color": "#8e8e8e", "font_style": "italic" },
      "comment.doc": { "color": "#8e8e8e", "font_style": "italic" },
      "variable": { "color": "#e2e2e2" },
      "property": { "color": "#22d3ee" }
    }
  }
}"##;

/// Registers the bundled fonts the theme names (SIL OFL, licenses in `assets/fonts`).
/// One file per weight: a variable font only yields its default weight here.
pub(crate) fn register_fonts(cx: &App) {
    cx.text_system()
        .add_fonts(vec![
            Cow::Borrowed(include_bytes!("../../assets/fonts/Inter-400.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../../assets/fonts/Inter-500.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../../assets/fonts/Inter-600.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../../assets/fonts/Inter-700.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../../assets/fonts/GeistMono-400.ttf").as_slice()),
            Cow::Borrowed(include_bytes!("../../assets/fonts/GeistMono-500.ttf").as_slice()),
        ])
        .expect("bundled fonts load");
}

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
        "postgres" | "postgresql" => theme.info,
        "sqlite" | "sqlite3" => theme.success,
        "mysql" => theme.warning,
        "sql server" | "sqlserver" => theme.cyan,
        "oracle" => theme.magenta,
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
    pub(crate) badge_teal: Hsla,
    pub(crate) active_pill_bg: Hsla,
    pub(crate) tree_selected_bg: Hsla,
}

pub(crate) fn islands_palette(theme: &Theme) -> IslandsPalette {
    IslandsPalette {
        shell_bg: theme.background,
        island_bg: theme.sidebar,
        island_border: theme.border,
        button_bg: theme.secondary,
        button_hover_bg: theme.secondary_hover,
        button_border: theme.input,
        badge_teal: theme.cyan,
        active_pill_bg: theme.accent,
        tree_selected_bg: theme.list_active,
    }
}

#[cfg(test)]
#[path = "tests/theme_tests.rs"]
mod tests;

/// Recessed surface for inputs and the empty-state card (the design's lowest container).
pub(crate) fn surface_lowest(theme: &gpui_kit::component::Theme) -> Hsla {
    if theme.is_dark() {
        gpui_kit::rgb(0x0e0e0e).into()
    } else {
        gpui_kit::white()
    }
}

/// Accent for a failed connection: the design's rose in dark, the theme's red in light.
pub(crate) fn error_accent(theme: &gpui_kit::component::Theme) -> Hsla {
    if theme.is_dark() {
        gpui_kit::rgb(0xfb7185).into()
    } else {
        theme.danger
    }
}

/// Card surface: one step off the content background.
pub(crate) fn surface_card(theme: &gpui_kit::component::Theme) -> Hsla {
    if theme.is_dark() {
        theme.sidebar
    } else {
        gpui_kit::white()
    }
}
