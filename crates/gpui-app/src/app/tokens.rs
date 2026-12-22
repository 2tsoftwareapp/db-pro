//! GPUI units for the design scale shared with the egui shell (`db-pro-design-tokens`).
//!
//! Type follows desktop database IDEs: 14 body and editor (the Kit `rem`), 13 chrome, 12 captions,
//! 11 badges. Text sizes are expressed in `rems` relative to the 14px base so global UI zoom
//! (`Cmd+=` / `Cmd+-` / `Cmd+0`) scales custom surfaces in lockstep with GPUI Kit controls.

use db_pro_design_tokens as scale;
use gpui_kit::{px, rems, Pixels, Rems};

const BASE_REM_PX: f32 = scale::FONT_SIZE_BODY_SM;

pub(crate) fn text_badge() -> Rems {
    rems(scale::FONT_SIZE_BADGE / BASE_REM_PX)
}

pub(crate) fn text_caption() -> Rems {
    rems(scale::FONT_SIZE_CAPTION / BASE_REM_PX)
}

pub(crate) fn text_ui() -> Rems {
    rems(scale::FONT_SIZE_UI_LABEL / BASE_REM_PX)
}

pub(crate) fn text_body() -> Rems {
    rems(scale::FONT_SIZE_BODY_SM / BASE_REM_PX)
}

pub(crate) fn text_panel_title() -> Rems {
    rems(scale::FONT_SIZE_SUBHEADING / BASE_REM_PX)
}

pub(crate) fn welcome_rem_size() -> Pixels {
    px(scale::WELCOME_REM_SIZE)
}

/// Fixed-size text for the welcome screen, which renders with its own rem size.
pub(crate) fn welcome_caption() -> Pixels {
    px(scale::FONT_SIZE_CAPTION)
}

pub(crate) fn welcome_ui() -> Pixels {
    px(scale::FONT_SIZE_UI_LABEL)
}

pub(crate) fn text_headline() -> Pixels {
    px(scale::FONT_SIZE_HEADLINE)
}

pub(crate) fn text_title() -> Pixels {
    px(scale::FONT_SIZE_TITLE)
}

pub(crate) fn welcome_drivers_width() -> Pixels {
    px(scale::WELCOME_DRIVERS_WIDTH)
}

pub(crate) fn welcome_actions_width() -> Pixels {
    px(scale::WELCOME_ACTIONS_WIDTH)
}

pub(crate) fn welcome_content_width() -> Pixels {
    px(scale::WELCOME_CONTENT_WIDTH)
}

pub(crate) fn welcome_column_min_width() -> Pixels {
    px(scale::WELCOME_COLUMN_MIN_WIDTH)
}

pub(crate) fn radius_xs() -> Pixels {
    px(scale::RADIUS_XS)
}

pub(crate) fn radius_sm() -> Pixels {
    px(scale::RADIUS_SM)
}

pub(crate) fn radius_md() -> Pixels {
    px(scale::RADIUS_MD)
}

pub(crate) fn radius_full() -> Pixels {
    px(scale::RADIUS_FULL)
}
