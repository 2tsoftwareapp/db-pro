use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    select::Select,
    ActiveTheme as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Styled as _};

use super::QueryWorkbench;

impl QueryWorkbench {
    pub(super) fn render_schema_overview_action(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.active_tab().query_schema.summary.is_none() {
            return div().into_any_element();
        }
        div()
            .flex_shrink_0()
            .child(
                Button::new("open-schema-overview")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Network)
                    .tooltip("Schema overview & ER diagram")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_schema_overview = true;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// Renders either the interactive schema picker (when multiple/selectable schemas exist)
    /// or the active schema label in the sidebar header — never both at once.
    pub(super) fn render_schema_header_slot(&self, cx: &mut Context<Self>) -> AnyElement {
        let schema = &self.active_tab().query_schema;
        if let Some(selector) = &schema.selector {
            return div()
                .flex_1()
                .min_w(px(120.))
                .child(
                    Select::new(selector)
                        .small()
                        .placeholder("All schemas")
                        .accessibility_label("Active schema")
                        .cleanable(true)
                        .w_full(),
                )
                .into_any_element();
        }
        div()
            .flex_1()
            .min_w(px(120.))
            .truncate()
            .text_size(tokens::text_ui())
            .font_medium()
            .text_color(cx.theme().colors.foreground)
            .child(schema.active_schema_label(cx))
            .into_any_element()
    }

    pub(super) fn render_schema_error_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let error = self.active_tab().query_schema.error.as_deref()?;
        Some(
            div()
                .px_1p5()
                .pb_1()
                .child(schema_status(
                    &format!("Schema list unavailable: {error}"),
                    cx.theme().danger,
                ))
                .into_any_element(),
        )
    }
}

fn schema_status(message: &str, color: gpui_kit::Hsla) -> impl IntoElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(color)
        .child(Label::new(message.to_owned()).text_color(color))
}
