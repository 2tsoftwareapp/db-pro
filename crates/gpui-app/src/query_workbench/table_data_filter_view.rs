//! The WHERE and ORDER BY boxes above the grid.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    list::ListState,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, AnyElement, Context, Entity, IntoElement, ParentElement as _, Styled as _};

use super::row_filter::FilterError;
use super::row_filter_list::{FilterBox, FilterSuggestions};
use super::table_data_filter::TableDataFilterState;
use super::QueryWorkbench;
use crate::app::tokens;

pub(super) fn render_table_data_filter(
    filter: &TableDataFilterState,
    busy: bool,
    cx: &mut Context<QueryWorkbench>,
) -> AnyElement {
    let where_box = filter_box(
        FilterBox::Where,
        (&filter.where_input, &filter.where_list),
        (LucideIcon::Funnel, "WHERE"),
        filter,
        cx,
    );
    let order_box = filter_box(
        FilterBox::OrderBy,
        (&filter.order_input, &filter.order_list),
        (LucideIcon::ArrowUpDown, "ORDER BY"),
        filter,
        cx,
    );
    let unapplied = filter.has_unapplied_text(cx);
    let apply = Button::new("apply-table-filter")
        .small()
        .map(|button| {
            if unapplied {
                button.primary()
            } else {
                button.secondary()
            }
        })
        .icon(LucideIcon::CornerDownLeft)
        .label("Apply")
        .disabled(busy)
        .on_click(cx.listener(|this, _, _, cx| this.apply_table_preview_filter(cx)));
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_grow(1.)
                        .flex_basis(gpui_kit::relative(0.6))
                        .min_w_0()
                        .child(where_box),
                )
                .child(
                    div()
                        .flex_grow(1.)
                        .flex_basis(gpui_kit::relative(0.4))
                        .min_w_0()
                        .child(order_box),
                )
                .child(apply),
        )
        .children(
            filter
                .error
                .as_ref()
                .map(|(filter_box, error)| render_filter_error(*filter_box, error, filter, cx)),
        )
        .into_any_element()
}

fn filter_box(
    filter_box: FilterBox,
    (input, list): (&Entity<InputState>, &Entity<ListState<FilterSuggestions>>),
    (icon, label): (LucideIcon, &'static str),
    filter: &TableDataFilterState,
    cx: &Context<QueryWorkbench>,
) -> impl IntoElement {
    let has_error = filter.error.as_ref().is_some_and(|(target, _)| *target == filter_box);
    let accent = if has_error {
        cx.theme().danger
    } else {
        cx.theme().magenta
    };
    let has_text = !input.read(cx).value().is_empty();
    let clear_input = input.clone();
    Input::new(input)
        .small()
        .w_full()
        .font_family(cx.theme().mono_font_family.clone())
        .aria_label(label)
        .list(list)
        .when(has_error, |input| input.border_color(cx.theme().danger))
        .prefix(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .pr_2()
                .border_r_1()
                .border_color(cx.theme().border)
                .text_size(tokens::text_caption())
                .text_color(accent)
                .child(Icon::new(icon).xsmall())
                .child(label),
        )
        .when(has_text, |input| {
            input.suffix(
                Button::new(format!("clear-{label}"))
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::X)
                    .tooltip("Clear")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        clear_input.update(cx, |input, cx| {
                            input.set_value("", window, cx);
                            input.focus(window, cx);
                        });
                        this.apply_table_preview_filter(cx);
                    })),
            )
        })
}

fn render_filter_error(
    target: FilterBox,
    error: &FilterError,
    filter: &TableDataFilterState,
    cx: &Context<QueryWorkbench>,
) -> impl IntoElement {
    let input = match target {
        FilterBox::Where => &filter.where_input,
        FilterBox::OrderBy => &filter.order_input,
    };
    let text = input.read(cx).value().to_string();
    let near = text
        .get(error.range.clone())
        .filter(|near| !near.is_empty() && !error.message.contains(near))
        .map(|near| format!(" near \"{near}\""))
        .unwrap_or_default();
    div()
        .flex()
        .items_center()
        .gap_2()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().danger)
        .child(Icon::new(LucideIcon::CircleAlert).xsmall())
        .child(div().min_w_0().truncate().child(format!("{}{near}", error.message)))
        .child(
            Button::new("open-filter-as-query")
                .link()
                .xsmall()
                .label("Open in Query")
                .tooltip("Continue in a query tab, where any SQL is allowed")
                .on_click(cx.listener(|this, _, window, cx| this.open_table_filter_as_query(window, cx))),
        )
}
