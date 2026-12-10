//! Primitive layer — raw values and shared scales for the native shell.
//!
//! Layer 1 of `Primitive → Semantic → Component`. Values here describe *how much*
//! (spacing, radius, type sizes, strokes, motion) or *which raw color* (`palette`),
//! never *what a value is for*. Scale constants are re-exported through the
//! `crate::tokens` facade so existing imports keep resolving; the raw palette is
//! intentionally private to this module tree so component rendering cannot read a
//! theme value without going through the semantic layer.

use egui::{FontFamily, FontId};

// ── 1–6. Shared scales live in `db-pro-design-tokens` ───────────────────────
//
// Spacing, radius, type, icon, stroke, elevation and motion values are shared with the GPUI app;
// only the egui `FontId` helpers stay here.

pub use db_pro_design_tokens::*;

pub fn font_display() -> FontId {
    FontId::new(FONT_SIZE_DISPLAY, FontFamily::Name("ui_medium".into()))
}

pub fn font_section_title() -> FontId {
    FontId::new(FONT_SIZE_SECTION_TITLE, FontFamily::Name("ui_medium".into()))
}

pub fn font_subheading() -> FontId {
    FontId::new(FONT_SIZE_SUBHEADING, FontFamily::Name("ui_medium".into()))
}

pub fn font_body() -> FontId {
    FontId::proportional(FONT_SIZE_BODY)
}

pub fn font_body_sm() -> FontId {
    FontId::proportional(FONT_SIZE_BODY_SM)
}

pub fn font_ui_label() -> FontId {
    FontId::new(FONT_SIZE_UI_LABEL, FontFamily::Name("ui_medium".into()))
}

pub fn font_caption() -> FontId {
    FontId::proportional(FONT_SIZE_CAPTION)
}

pub fn font_mono_ui() -> FontId {
    FontId::monospace(FONT_SIZE_MONO_UI)
}

pub fn font_mono_sm() -> FontId {
    FontId::monospace(FONT_SIZE_MONO_SM)
}

pub fn font_icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("lucide".into()))
}

// ── 7. Raw light/dark palettes ───────────────────────────────────────────────
//
// Raw values only — no role is implied here. `super::semantic` maps these onto
// purpose-based roles per theme. Neutrals are numbered as a ladder within each
// palette (lighter = lower); hue names carry their own step. The exact hex lives
// in the doc comment so a drift is visible at the definition site.

/// Raw palette values for the Codex-aligned light theme.
pub mod light {
    use egui::Color32;

    // Neutrals. Numbered by darkness: a higher step is darker.
    pub const NEUTRAL_0: Color32 = Color32::from_rgb(255, 255, 255); // #ffffff
    /// App canvas — one step below the white top plane so a raised card is visible.
    pub const NEUTRAL_40: Color32 = Color32::from_rgb(248, 248, 248); // #f8f8f8
    /// Resting field fill: a filled input reads against the white card it sits on.
    pub const NEUTRAL_75: Color32 = Color32::from_rgb(246, 246, 246); // #f6f6f6
    /// Chrome panel (sidebars, toolbars, status bar).
    pub const NEUTRAL_85: Color32 = Color32::from_rgb(243, 243, 243); // #f3f3f3
    /// Hairline borders (`border.subtle`).
    pub const NEUTRAL_100: Color32 = Color32::from_rgb(241, 241, 241); // #f1f1f1
    /// Quiet fill for disabled controls, icon boxes and secondary buttons.
    pub const NEUTRAL_110: Color32 = Color32::from_rgb(240, 240, 240); // #f0f0f0
    /// Pointer hover wash.
    pub const NEUTRAL_135: Color32 = Color32::from_rgb(237, 237, 237); // #ededed
    /// Default border / separator, and the resting stroke around a text field.
    pub const NEUTRAL_150: Color32 = Color32::from_rgb(229, 229, 229); // #e5e5e5
    /// Selected-row / active wash — stronger than hover.
    pub const NEUTRAL_155: Color32 = Color32::from_rgb(231, 231, 231); // #e7e7e7
    /// Strong border: hover outline, card hover edge.
    pub const NEUTRAL_175: Color32 = Color32::from_rgb(212, 212, 212); // #d4d4d4
    pub const NEUTRAL_450: Color32 = Color32::from_rgb(138, 138, 138); // #8a8a8a
    /// Tertiary/muted text that still clears 4.5:1 on the darkest interactive wash
    /// (`NEUTRAL_155`, selected rows), not just on the chrome panel.
    pub const NEUTRAL_525: Color32 = Color32::from_rgb(100, 100, 100); // #646464
    pub const NEUTRAL_550: Color32 = Color32::from_rgb(110, 110, 110); // #6e6e6e
    pub const NEUTRAL_575: Color32 = Color32::from_rgb(100, 100, 110); // #64646e
    pub const NEUTRAL_600: Color32 = Color32::from_rgb(95, 95, 95); // #5f5f5f
    pub const NEUTRAL_900: Color32 = Color32::from_rgb(26, 28, 31); // #1a1c1f
    pub const NEUTRAL_950: Color32 = Color32::from_rgb(26, 28, 31); // #1a1c1f

    // Accent (Modern Blue).
    pub const BLUE_50: Color32 = Color32::from_rgb(230, 242, 255); // #e6f2ff
    pub const BLUE_500: Color32 = Color32::from_rgb(0, 111, 204); // #006fcc
    /// Accent text on an interactive wash (`hover`/`selected`) and the primary
    /// button's hover fill. One step deeper than `BLUE_500` so accent text keeps
    /// 4.5:1 on the darker light washes instead of landing at ~4.2:1.
    pub const BLUE_650: Color32 = Color32::from_rgb(0, 95, 168); // #005fa8
    pub const BLUE_700: Color32 = Color32::from_rgb(37, 99, 235); // #2563eb

    // Shipped status colors.
    pub const GREEN_600: Color32 = Color32::from_rgb(21, 128, 61); // #15803d
    pub const AMBER_600: Color32 = Color32::from_rgb(180, 83, 9); // #b45309
    pub const RED_600: Color32 = Color32::from_rgb(185, 28, 28); // #b91c1c

    // SQL syntax hues (restrained Zed-like light palette; not UI accent clones).
    pub const INDIGO_700: Color32 = Color32::from_rgb(55, 65, 180); // #3741b4
    pub const GREEN_700: Color32 = Color32::from_rgb(15, 118, 70); // #0f7646
    pub const AMBER_700: Color32 = Color32::from_rgb(180, 83, 9); // #b45309
    pub const PURPLE_700: Color32 = Color32::from_rgb(126, 34, 206); // #7e22ce
    pub const CYAN_700: Color32 = Color32::from_rgb(14, 116, 144); // #0e7490

    // Categorical data-viz hues (chart series). Deep tints read on white
    // surfaces; series order lives in `semantic::Chart`.
    pub const CHART_RED_600: Color32 = Color32::from_rgb(220, 38, 38); // #dc2626
    pub const CHART_PURPLE_600: Color32 = Color32::from_rgb(147, 51, 234); // #9333ea

    /// Modal scrim: black at ~15% so the dialog stays the brightest surface.
    pub const SCRIM: Color32 = Color32::from_black_alpha(38);
}

/// Raw palette values for the ChatGPT / OpenAI monochrome dark theme.
pub mod dark {
    use egui::Color32;

    // Neutrals.
    pub const NEUTRAL_0: Color32 = Color32::from_rgb(255, 255, 255); // #ffffff
    pub const NEUTRAL_50: Color32 = Color32::from_rgb(236, 236, 236); // #ececec (primary text & white pill)
    pub const NEUTRAL_200: Color32 = Color32::from_rgb(180, 180, 180); // #b4b4b4 (secondary text)
    pub const NEUTRAL_350: Color32 = Color32::from_rgb(160, 160, 160); // #a0a0a0 (tertiary text)
    pub const NEUTRAL_450: Color32 = Color32::from_rgb(153, 153, 153); // #999999 (muted text, ≥4.5:1 on elevated)
    pub const NEUTRAL_500: Color32 = Color32::from_rgb(90, 90, 90); // #5a5a5a (disabled)
    pub const NEUTRAL_650: Color32 = Color32::from_rgb(74, 74, 74); // #4a4a4a (border strong)
    pub const NEUTRAL_700: Color32 = Color32::from_rgb(58, 58, 58); // #3a3a3a (border default)
    pub const NEUTRAL_740: Color32 = Color32::from_rgb(44, 44, 44); // #2c2c2c (border subtle)
    pub const NEUTRAL_750: Color32 = Color32::from_rgb(52, 52, 52); // #343434 (surface hover)
    pub const NEUTRAL_775: Color32 = Color32::from_rgb(40, 40, 40); // #282828 (surface subtle)
    pub const NEUTRAL_780: Color32 = Color32::from_rgb(47, 47, 47); // #2f2f2f (surface elevated & cards)
    pub const NEUTRAL_810: Color32 = Color32::from_rgb(23, 23, 23); // #171717 (surface panel / sidebar)
    pub const NEUTRAL_850: Color32 = Color32::from_rgb(33, 33, 33); // #212121 (surface canvas / app)
    pub const NEUTRAL_900: Color32 = Color32::from_rgb(13, 13, 13); // #0d0d0d (pure dark)

    // Status / Accent.
    pub const GREEN_500: Color32 = Color32::from_rgb(16, 163, 127); // #10a37f (OpenAI Emerald)
    pub const AMBER_400: Color32 = Color32::from_rgb(234, 179, 8); // #eab308
    pub const RED_400: Color32 = Color32::from_rgb(239, 68, 68); // #ef4444
    /// Deep danger for filled controls (destructive buttons) — dark enough that
    /// `text_on_solid` keeps a white label, where `RED_400` would flip to black.
    pub const RED_700: Color32 = Color32::from_rgb(153, 27, 27); // #991b1b
    pub const BLUE_450: Color32 = Color32::from_rgb(96, 165, 250); // #60a5fa

    // SQL syntax hues.
    pub const PURPLE_400: Color32 = Color32::from_rgb(199, 146, 234); // #c792ea
    pub const CYAN_300: Color32 = Color32::from_rgb(137, 221, 255); // #89ddff

    // Categorical data-viz hues (chart series). Brighter tints stay legible
    // against the charcoal canvas; series order lives in `semantic::Chart`.
    pub const CHART_BLUE_400: Color32 = Color32::from_rgb(66, 133, 244); // #4285f4
    pub const CHART_RED_400: Color32 = Color32::from_rgb(219, 68, 55); // #db4437
    pub const CHART_YELLOW_400: Color32 = Color32::from_rgb(244, 180, 0); // #f4b400
    pub const CHART_GREEN_500: Color32 = Color32::from_rgb(15, 157, 88); // #0f9d58
    pub const CHART_PURPLE_400: Color32 = Color32::from_rgb(171, 71, 188); // #ab47bc
    pub const CHART_CYAN_500: Color32 = Color32::from_rgb(0, 172, 193); // #00acc1

    /// Modal scrim: black at ~29% to dim the workstation surfaces.
    pub const SCRIM: Color32 = Color32::from_black_alpha(74);
}
