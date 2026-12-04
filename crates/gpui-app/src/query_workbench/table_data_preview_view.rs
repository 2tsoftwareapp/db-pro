use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName,
    alert::Alert,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    label::Label,
    spinner::Spinner,
    table::DataTable,
};
use gpui_kit::{Context, IntoElement, ParentElement as _, Styled as _, Window, div, px};

use super::{
    QueryWorkbench,
    table_data_edit_view::{prepare_editor, render_controls},
    table_data_filter_view::render_table_data_filter,
    table_data_preview,
    table_data_structure_view::render_table_structure,
};

impl QueryWorkbench {
    pub(super) fn render_table_data_preview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let workbench = cx.weak_entity();
        let Some(preview) = self.table_preview.as_mut() else {
            return centered_message("No table selected.", cx.theme().muted_foreground).into_any_element();
        };
        prepare_editor(preview, window, cx);
        table_data_preview::ensure_table_state(preview, window, cx, workbench);

        let title = format!("{}.{}", preview.schema, preview.table);
        let filter_bar = render_table_data_filter(
            &preview.filter,
            preview.request_id.is_some() || preview.edit.is_pending(),
            cx,
        );
        let status = preview_status(preview, cx);
        let content = preview_content(preview, cx);
        let edit_controls = render_controls(preview, self.connection.readonly, preview.request_id.is_some(), cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().flex().flex_col().child(Label::new(title)).child(
                        div().text_size(px(12.)).text_color(cx.theme().muted_foreground).child(
                            Label::new("Preview rows, stage edits, then apply").text_color(cx.theme().muted_foreground),
                        ),
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("toggle-table-structure")
                                    .secondary()
                                    .label(if preview.show_structure {
                                        "Hide structure"
                                    } else {
                                        "Structure"
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.toggle_table_structure();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("reload-table-preview")
                                    .secondary()
                                    .label("Reload")
                                    .disabled(
                                        preview.request_id.is_some()
                                            || preview.table_info_request.is_some()
                                            || preview.edit.is_pending(),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.reload_table_preview();
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("back-to-query")
                                    .secondary()
                                    .label("Back to query")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.close_table_preview();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(filter_bar)
            .child(if preview.show_structure {
                render_table_structure(preview, cx).into_any_element()
            } else {
                div().into_any_element()
            })
            .child(edit_controls)
            .child(status)
            .child(content)
            .into_any_element()
    }
}

fn preview_status(
    preview: &table_data_preview::TableDataPreview,
    cx: &mut Context<QueryWorkbench>,
) -> impl IntoElement {
    let label = if preview.request_id.is_some() {
        "Loading rows…".to_owned()
    } else if preview.error.is_some() {
        "Load failed".to_owned()
    } else {
        let row_count = preview.result.as_ref().map_or(0, |result| result.rows.len()) as u64;
        let first = if row_count == 0 { 0 } else { preview.offset + 1 };
        let last = preview.offset.saturating_add(row_count).min(preview.total_rows);
        format!("Rows {first}–{last} of {}", preview.total_rows)
    };
    let color = if preview.error.is_some() {
        cx.theme().danger
    } else {
        cx.theme().muted_foreground
    };
    let previous_enabled = preview.offset > 0 && preview.request_id.is_none() && !preview.edit.is_pending();
    let next_enabled = preview.offset.saturating_add(table_data_preview::PAGE_SIZE) < preview.total_rows
        && preview.request_id.is_none()
        && !preview.edit.is_pending();

    div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(12.))
                .text_color(color)
                .child(Label::new(label).text_color(color)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Button::new("previous-table-page")
                        .secondary()
                        .label("Previous")
                        .disabled(!previous_enabled)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.previous_table_preview_page();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("next-table-page")
                        .secondary()
                        .label("Next")
                        .disabled(!next_enabled)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.next_table_preview_page();
                            cx.notify();
                        })),
                ),
        )
}

fn preview_content(preview: &table_data_preview::TableDataPreview, cx: &Context<QueryWorkbench>) -> impl IntoElement {
    if let Some(error) = &preview.error {
        return render_preview_error(error);
    }
    if preview.request_id.is_some() {
        return centered_loading_preview(cx).into_any_element();
    }
    let Some(result) = &preview.result else {
        return centered_message("No table data loaded.", cx.theme().muted_foreground).into_any_element();
    };
    if result.rows.is_empty() {
        return render_empty_preview(preview.filter.applied().is_some(), cx);
    }
    let Some(table) = &preview.table_state else {
        return centered_message("Preparing table…", cx.theme().muted_foreground).into_any_element();
    };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .child(DataTable::new(table).stripe(false).bordered(true))
        .into_any_element()
}

fn render_preview_error(error: &str) -> gpui_kit::AnyElement {
    preview_state(
        Alert::error("table-preview-error", error.to_owned())
            .title("Could not load table rows")
            .max_w(px(560.))
            .into_any_element(),
    )
}

fn render_empty_preview(filter_applied: bool, cx: &Context<QueryWorkbench>) -> gpui_kit::AnyElement {
    let (title, description, icon) = if filter_applied {
        (
            "No rows match this filter.",
            "Clear the filter to show all rows again.",
            IconName::Search,
        )
    } else {
        (
            "This table is empty.",
            "There are no rows to display in this table.",
            IconName::Inbox,
        )
    };
    preview_state(
        Empty::new()
            .max_w(px(560.))
            .header(
                EmptyHeader::new()
                    .media(
                        EmptyMedia::new()
                            .with_variant(EmptyMediaVariant::Icon)
                            .child(Icon::new(icon).size(px(20.)).text_color(cx.theme().muted_foreground)),
                    )
                    .title(EmptyTitle::new().child(Label::new(title)))
                    .description(EmptyDescription::new().child(Label::new(description))),
            )
            .into_any_element(),
    )
}

fn centered_message(message: impl Into<String>, color: gpui_kit::gpui::Hsla) -> impl IntoElement {
    div()
        .flex()
        .flex_1()
        .min_h(px(0.))
        .items_center()
        .justify_center()
        .text_color(color)
        .child(Label::new(message.into()).text_color(color))
}

fn centered_loading_preview(cx: &Context<QueryWorkbench>) -> impl IntoElement {
    div()
        .flex()
        .flex_1()
        .min_h(px(0.))
        .items_center()
        .justify_center()
        .gap_2()
        .child(Spinner::new().color(cx.theme().muted_foreground))
        .child(Label::new("Loading table rows…"))
}

fn preview_state(content: gpui_kit::AnyElement) -> gpui_kit::AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .items_center()
        .justify_center()
        .child(content)
        .into_any_element()
}
