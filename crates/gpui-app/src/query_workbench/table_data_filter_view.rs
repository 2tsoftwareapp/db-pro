use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    select::Select,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, Styled as _};

use super::{
    table_data_filter::{operator_label, operator_needs_value, TableDataFilterState},
    QueryWorkbench,
};

pub(super) fn render_table_data_filter(
    filter: &TableDataFilterState,
    request_pending: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let Some(selector) = filter.selector() else {
        return div().into_any_element();
    };
    let applied = filter.applied();
    let needs_value = operator_needs_value(&filter.selected_operator(cx));
    let can_clear = !applied.is_empty() || !filter.input().read(cx).value().trim().is_empty();

    let mut builder_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(LucideIcon::ListFilter).xsmall())
                .child(Label::new("Filter table").text_color(cx.theme().muted_foreground)),
        )
        .child(
            div().w(px(145.)).flex_shrink_0().child(
                Select::new(selector)
                    .xsmall()
                    .placeholder("Column")
                    .accessibility_label("Column to filter")
                    .w_full(),
            ),
        )
        .child(
            div().w(px(108.)).flex_shrink_0().child(
                Select::new(filter.operator_selector())
                    .xsmall()
                    .placeholder("Operator")
                    .accessibility_label("Filter operator")
                    .w_full(),
            ),
        );

    if needs_value {
        builder_row = builder_row.child(
            div()
                .w(px(180.))
                .flex_shrink_0()
                .child(Input::new(filter.input()).xsmall()),
        );
    }

    builder_row = builder_row
        .child(
            Button::new("apply-table-filter")
                .primary()
                .xsmall()
                .icon(LucideIcon::Plus)
                .label("Add")
                .disabled(request_pending || !filter.can_apply(cx))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.apply_table_preview_filter(window, cx);
                    cx.notify();
                })),
        )
        .child(
            Button::new("clear-table-filter")
                .ghost()
                .xsmall()
                .label("Clear")
                .disabled(request_pending || !can_clear)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.clear_table_preview_filter(window, cx);
                    cx.notify();
                })),
        );

    if applied.is_empty() {
        return builder_row.into_any_element();
    }

    let mut chips_row = div().flex().flex_wrap().items_center().gap_1p5();
    for (idx, cond) in applied.iter().enumerate() {
        let op = operator_label(&cond.operator);
        let text = if operator_needs_value(&cond.operator) {
            format!("{} {op} {}", cond.column, cond.value)
        } else {
            format!("{} {op}", cond.column)
        };
        chips_row = chips_row.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .pl_2()
                .pr_1()
                .py_0p5()
                .rounded(tokens::radius_sm())
                .bg(cx.theme().secondary)
                .border_1()
                .border_color(cx.theme().border)
                .child(div().text_size(tokens::text_badge()).child(Label::new(text)))
                .child(
                    Button::new(("remove-table-filter", idx))
                        .ghost()
                        .xsmall()
                        .icon(LucideIcon::X)
                        .disabled(request_pending)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_table_preview_filter(idx);
                            cx.notify();
                        })),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(builder_row)
        .child(chips_row)
        .into_any_element()
}
