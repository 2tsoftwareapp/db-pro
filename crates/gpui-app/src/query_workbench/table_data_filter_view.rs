use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    select::Select,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, Styled as _};

use super::{table_data_filter::TableDataFilterState, QueryWorkbench};

pub(super) fn render_table_data_filter(
    filter: &TableDataFilterState,
    request_pending: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let Some(selector) = filter.selector() else {
        return div().into_any_element();
    };
    let can_clear = filter.applied().is_some() || !filter.input().read(cx).value().trim().is_empty();
    let applied_description = filter
        .applied()
        .map(|applied| format!("{} contains {}", applied.column, applied.value));

    let mut content = div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(LucideIcon::ListFilter).xsmall())
                .child(Label::new("Filter table").text_color(cx.theme().muted_foreground)),
        )
        .child(
            div().w(px(160.)).flex_shrink_0().child(
                Select::new(selector)
                    .xsmall()
                    .placeholder("Column")
                    .accessibility_label("Column to filter")
                    .w_full(),
            ),
        )
        .child(
            div()
                .w(px(220.))
                .flex_shrink_0()
                .child(Input::new(filter.input()).xsmall()),
        )
        .child(
            Button::new("apply-table-filter")
                .primary()
                .xsmall()
                .label("Apply")
                .disabled(request_pending || !filter.can_apply(cx))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.apply_table_preview_filter(cx);
                    cx.notify();
                })),
        )
        .child(
            Button::new("clear-table-filter")
                .secondary()
                .xsmall()
                .label("Clear")
                .disabled(request_pending || !can_clear)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.clear_table_preview_filter(window, cx);
                    cx.notify();
                })),
        );
    if let Some(description) = applied_description {
        content = content.child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .pl_1()
                .child(Label::new(format!("Active: {description}")).text_color(cx.theme().muted_foreground)),
        );
    }
    content.into_any_element()
}
