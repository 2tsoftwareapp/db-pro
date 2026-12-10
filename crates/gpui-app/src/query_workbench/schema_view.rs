use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    label::Label,
    select::Select,
    ActiveTheme as _, Sizable as _,
};
use gpui_kit::{div, Context, IntoElement, ParentElement as _, Styled as _};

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
                    .small()
                    .icon(LucideIcon::Network)
                    .tooltip("Schema overview & ER diagram")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_schema_overview = true;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// The header shows a schema row only when there is a choice, a load or an error to show.
    pub(super) fn schema_control_visible(&self) -> bool {
        let schema = &self.active_tab().query_schema;
        schema.selector.is_some() || schema.request_id.is_some() || schema.error.is_some()
    }

    pub(super) fn render_schema_control(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let schema = &self.active_tab().query_schema;
        if let Some(selector) = &schema.selector {
            return div()
                .child(
                    Select::new(selector)
                        .small()
                        .placeholder("Connection default")
                        .accessibility_label("Query schema")
                        .cleanable(true)
                        .w_full(),
                )
                .into_any_element();
        }
        if let Some(error) = &schema.error {
            return schema_status(&format!("Schema list unavailable: {error}"), cx.theme().danger).into_any_element();
        }
        schema_status("Loading schema…", cx.theme().muted_foreground).into_any_element()
    }
}

fn schema_status(message: &str, color: gpui_kit::Hsla) -> impl IntoElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(color)
        .child(Label::new(message.to_owned()).text_color(color))
}
