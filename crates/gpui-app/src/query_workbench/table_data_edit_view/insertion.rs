use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, div, px};

use super::super::{QueryWorkbench, table_data_edit::insertion::InsertRowForm, table_data_preview::TableDataPreview};

pub(super) fn render_add_row_button(
    preview: &TableDataPreview,
    read_only: bool,
    request_pending: bool,
    mutation_allowed: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            Button::new("open-table-preview-insert")
                .secondary()
                .label("Add row")
                .disabled(
                    !mutation_allowed
                        || request_pending
                        || preview.edit.editing_cell().is_some()
                        || preview.edit.delete_confirmation_open(),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.begin_table_preview_insert(window, cx);
                    cx.notify();
                })),
        )
        .child(Label::new(if read_only {
            "This connection is read-only."
        } else if preview.table_info.is_none() {
            "Loading table structure…"
        } else {
            "Generated and identity columns are filled by the database."
        }))
        .into_any_element()
}

pub(super) fn render(form: &InsertRowForm, disabled: bool, cx: &mut Context<QueryWorkbench>) -> impl IntoElement {
    let mut fields = div().flex().flex_col().gap_1().max_h(px(260.)).overflow_y_scrollbar();
    for (index, (column, input, mode)) in form.fields().enumerate() {
        fields = fields.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(250.))
                        .flex()
                        .flex_col()
                        .child(Label::new(column.name.clone()))
                        .child(Label::new(column.data_type.clone()).text_color(cx.theme().muted_foreground)),
                )
                .child(div().w(px(320.)).child(Input::new(input)))
                .child(
                    Button::new(format!("insert-column-mode-{index}"))
                        .secondary()
                        .label(mode)
                        .disabled(disabled)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cycle_table_preview_insert_mode(index);
                            cx.notify();
                        })),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_2()
        .child(Label::new(
            "New row · Choose Value, NULL, or Default. Default-only inserts need a Value or NULL.",
        ))
        .child(if form.is_empty() {
            Label::new("All table columns are identity or generated columns.")
                .text_color(cx.theme().muted_foreground)
                .into_any_element()
        } else {
            fields.into_any_element()
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("stage-table-preview-insert")
                        .primary()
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
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.cancel_table_preview_insert();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}
