//! GPUI units for the design scale shared with the egui shell (`db-pro-design-tokens`).
//!
//! Type follows desktop database IDEs: 14 body and editor (the Kit `rem`), 13 chrome, 12 captions,
//! 11 badges. Panels and pages each get one title size so sections do not drift apart.

use db_pro_design_tokens as scale;
use gpui_kit::{px, Pixels};

pub(crate) fn text_badge() -> Pixels {
    px(scale::FONT_SIZE_BADGE)
}

pub(crate) fn text_caption() -> Pixels {
    px(scale::FONT_SIZE_CAPTION)
}

pub(crate) fn text_ui() -> Pixels {
    px(scale::FONT_SIZE_UI_LABEL)
}

pub(crate) fn text_body() -> Pixels {
    px(scale::FONT_SIZE_BODY_SM)
}

pub(crate) fn text_panel_title() -> Pixels {
    px(scale::FONT_SIZE_SUBHEADING)
}

pub(crate) fn text_page_title() -> Pixels {
    px(scale::FONT_SIZE_SECTION_TITLE)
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
