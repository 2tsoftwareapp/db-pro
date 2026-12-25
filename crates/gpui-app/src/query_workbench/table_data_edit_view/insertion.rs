use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, Styled as _};

use super::super::{table_data_edit::insertion::InsertRowForm, QueryWorkbench};
use crate::app::tokens;

pub(super) fn render(form: &InsertRowForm, disabled: bool, cx: &mut Context<QueryWorkbench>) -> impl IntoElement {
    let body = if form.is_empty() {
        Label::new("All table columns are identity or generated columns.")
            .text_color(cx.theme().muted_foreground)
            .into_any_element()
    } else {
        render_insert_fields(form, disabled, cx).into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .gap_2()
        .px_4()
        .py_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .text_size(tokens::text_caption())
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().font_semibold().text_size(tokens::text_body()).child("New row"))
                .child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child("The button beside a field switches between a value, NULL and the default."),
                ),
        )
        .child(body)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("stage-table-preview-insert")
                        .primary()
                        .small()
                        .label("Stage row")
                        .disabled(disabled || form.is_empty() || !form.can_stage())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.stage_table_preview_insert(cx);
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("cancel-table-preview-insert")
                        .secondary()
                        .small()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_table_preview_insert();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

fn render_insert_fields(form: &InsertRowForm, disabled: bool, cx: &mut Context<QueryWorkbench>) -> impl IntoElement {
    let mut fields = div().flex().flex_col().gap_1().max_h(px(260.)).overflow_y_scrollbar();
    for (index, (column, input, mode)) in form.fields().enumerate() {
        fields = fields.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div().w(px(250.)).flex().flex_col().child(column.name.clone()).child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(column.data_type.clone()),
                    ),
                )
                .child(div().w(px(320.)).child(Input::new(input).small()))
                .child(
                    Button::new(format!("insert-column-mode-{index}"))
                        .secondary()
                        .small()
                        .label(mode)
                        .disabled(disabled)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cycle_table_preview_insert_mode(index);
                            cx.notify();
                        })),
                ),
        );
    }
    fields
}
