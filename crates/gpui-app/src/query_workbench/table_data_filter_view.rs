use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    select::Select,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::{QueryWorkbench, table_data_filter::TableDataFilterState};

pub(super) fn render_table_data_filter(
    filter: &TableDataFilterState,
    request_pending: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let Some(selector) = filter.selector() else {
        return div()
            .text_color(cx.theme().muted_foreground)
            .child(Label::new("No text columns to filter.").text_color(cx.theme().muted_foreground))
            .into_any_element();
    };
    let can_clear = filter.applied().is_some() || !filter.input().read(cx).value().trim().is_empty();
    let applied_description = filter
        .applied()
        .map(|applied| format!("{} contains {}", applied.column, applied.value));

    let mut content = div()
        .flex()
        .items_center()
        .gap_2()
        .child(Label::new("Filter"))
        .child(
            Select::new(selector)
                .placeholder("Text column")
                .accessibility_label("Column to filter")
                .w(px(200.)),
        )
        .child(div().w(px(280.)).child(Input::new(filter.input())))
        .child(
            Button::new("apply-table-filter")
                .primary()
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
                .label("Clear")
                .disabled(request_pending || !can_clear)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.clear_table_preview_filter(window, cx);
                    cx.notify();
                })),
        );
    if let Some(description) = applied_description {
        content = div().flex().flex_col().gap_1().child(content).child(
            div()
                .text_size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .child(Label::new(format!("Active filter: {description}")).text_color(cx.theme().muted_foreground)),
        );
    }
    content.into_any_element()
}
