use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{div, px, Context, IntoElement, ParentElement as _, Styled as _};

use super::super::{table_data_edit::insertion::InsertRowForm, table_data_preview::TableDataPreview, QueryWorkbench};

pub(in crate::query_workbench) fn render_add_row_button(
    preview: &TableDataPreview,
    read_only: bool,
    request_pending: bool,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let mutation_allowed = !read_only
        && preview.table_info.is_some()
        && !preview.edit.outcome_unknown
        && !preview.edit.conflict_requires_discard
        && !preview.edit.is_pending();
    let tooltip = if read_only {
        "This connection is read-only"
    } else if preview.table_info.is_none() {
        "Loading table structure…"
    } else {
        "Insert a new row (generated & identity columns are filled automatically)"
    };
    Button::new("open-table-preview-insert")
        .secondary()
        .xsmall()
        .icon(LucideIcon::Plus)
        .label("Add row")
        .tooltip(tooltip)
        .disabled(
            !mutation_allowed
                || request_pending
                || preview.edit.insert_form().is_some()
                || preview.edit.editing_cell().is_some()
                || preview.edit.delete_confirmation_open(),
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.begin_table_preview_insert(window, cx);
            cx.notify();
        }))
}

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
        .p_2()
        .child(Label::new(
            "New row · Choose Value, NULL, or Default. Generated & identity columns are filled automatically.",
        ))
        .child(body)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("stage-table-preview-insert")
                        .primary()
                        .xsmall()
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
                        .xsmall()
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
                    div()
                        .w(px(250.))
                        .flex()
                        .flex_col()
                        .child(Label::new(column.name.clone()))
                        .child(Label::new(column.data_type.clone()).text_color(cx.theme().muted_foreground)),
                )
                .child(div().w(px(320.)).child(Input::new(input).xsmall()))
                .child(
                    Button::new(format!("insert-column-mode-{index}"))
                        .secondary()
                        .xsmall()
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
