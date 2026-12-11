use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    input::Input,
    label::Label,
    spinner::Spinner,
    tab::{Tab, TabBar},
    table::DataTable,
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Styled as _,
    Window,
};

use super::cell_inspector_view::{render_record_inspector_drawer, RecordInspectorEvent, RecordInspectorInput};
use super::table_data_preview::TablePreviewMode;
use super::table_data_profile_view::render_table_profile_view;
use super::{
    table_data_edit_view::{prepare_editor, render_controls},
    table_data_filter_view::render_table_data_filter,
    table_data_preview,
    table_data_structure_view::render_table_structure,
    QueryWorkbench,
};
use crate::app::notifications::FeedbackLevel;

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

        let header = self.render_preview_header(cx);
        let mode = self.table_preview.as_ref().map_or(TablePreviewMode::Data, |p| p.mode);
        let body = match mode {
            TablePreviewMode::Profile => {
                let preview = self.table_preview.as_ref().expect("checked above");
                let profile_body =
                    render_table_profile_view(preview.result.as_ref(), preview.profile_table.as_ref(), cx);
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .gap_2()
                    .child(header)
                    .child(profile_body)
                    .into_any_element()
            }
            TablePreviewMode::Structure => {
                let preview = self.table_preview.as_ref().expect("checked above");
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .gap_2()
                    .child(header)
                    .child(render_table_structure(preview, cx))
                    .into_any_element()
            }
            TablePreviewMode::Data => self.render_preview_data_body(header, cx),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key.eq_ignore_ascii_case("escape") && this.handle_table_preview_escape() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(body)
            .into_any_element()
    }

    fn handle_table_preview_escape(&mut self) -> bool {
        if self.value_inspector.is_some() {
            self.value_inspector = None;
            return true;
        }
        let Some(preview) = self.table_preview.as_mut() else {
            return false;
        };
        if preview.record_inspector_row.take().is_some() {
            return true;
        }
        if preview.edit.insert_form().is_some() {
            preview.edit.cancel_insert_form();
            return true;
        }
        if preview.edit.editing_cell().is_none() && preview.edit.staged_count() == 0 {
            self.close_table_preview();
            return true;
        }
        false
    }

    fn render_preview_data_body(&self, header: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let Some(preview) = self.table_preview.as_ref() else {
            return div().into_any_element();
        };
        let filter_bar = render_table_data_filter(
            &preview.filter,
            preview.request_id.is_some() || preview.edit.is_pending(),
            cx,
        );
        let status = preview_status(preview, cx);
        let content = self.preview_content(preview, cx);
        let edit_controls = render_controls(preview, self.connection.readonly, preview.request_id.is_some(), cx);

        let colors = cx.theme().colors;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .px_2()
                    .py_1p5()
                    .child(filter_bar)
                    .child(edit_controls),
            )
            .child(content)
            .child(
                div()
                    .px_2()
                    .py_1()
                    .border_t_1()
                    .border_color(colors.border)
                    .child(status),
            )
            .into_any_element()
    }

    fn preview_content(&self, preview: &table_data_preview::TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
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
            return render_empty_preview(!preview.filter.applied().is_empty(), cx);
        }
        let Some(table) = &preview.table_state else {
            return centered_message("Preparing table…", cx.theme().muted_foreground).into_any_element();
        };
        let grid = div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .child(DataTable::new(table).stripe(true).bordered(true));
        let drawer = self.render_preview_record_drawer(preview, table, cx);
        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .child(grid)
            .children(drawer)
            .into_any_element()
    }

    fn render_preview_record_drawer(
        &self,
        preview: &table_data_preview::TableDataPreview,
        table: &gpui_kit::Entity<gpui_kit::component::table::TableState<super::table_data_table::TableDataRows>>,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let row_idx = preview.record_inspector_row?;
        let result = table.read(cx).delegate().result();
        let row = result.rows.get(row_idx)?;
        let entity = cx.weak_entity();
        let drawer = render_record_inspector_drawer(
            RecordInspectorInput {
                row_index: row_idx,
                columns: &result.columns,
                row,
            },
            move |event, window, cx| {
                let _ = entity.update(cx, |this, cx| match event {
                    RecordInspectorEvent::Close => {
                        if let Some(p) = &mut this.table_preview {
                            p.record_inspector_row = None;
                        }
                        cx.notify();
                    }
                    RecordInspectorEvent::Inspect(col_ix) => {
                        this.open_table_preview_cell_inspector(row_idx, col_ix, window, cx);
                    }
                    RecordInspectorEvent::CopyField(_) => {
                        this.push_toast(FeedbackLevel::Info, "Copied", "Copied column name.");
                        cx.notify();
                    }
                    RecordInspectorEvent::CopyValue(_) => {
                        this.push_toast(FeedbackLevel::Info, "Copied", "Copied cell value.");
                        cx.notify();
                    }
                });
            },
            cx,
        );
        Some(drawer)
    }
    fn render_preview_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(preview) = self.table_preview.as_ref() else {
            return div().into_any_element();
        };
        let title = format!("{}.{}", preview.schema, preview.table);
        let mode_index = TablePreviewMode::ALL
            .iter()
            .position(|m| *m == preview.mode)
            .unwrap_or(0);
        let mode_tabs = TabBar::new("table-preview-mode-tabs")
            .segmented()
            .small()
            .selected_index(mode_index)
            .children(TablePreviewMode::ALL.into_iter().map(|m| Tab::new().label(m.label())))
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                if let Some(mode) = TablePreviewMode::ALL.get(*index).copied() {
                    this.set_table_preview_mode(mode);
                    cx.notify();
                }
            }));

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .min_h(px(36.))
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().text_size(tokens::text_body()).font_semibold().child(title))
                    .child(mode_tabs),
            )
            .child(self.render_preview_header_actions(preview, cx))
            .into_any_element()
    }

    fn render_preview_header_actions(
        &self,
        preview: &table_data_preview::TableDataPreview,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = preview.request_id.is_some() || preview.table_info_request.is_some() || preview.edit.is_pending();
        let show_data_actions = preview.mode == TablePreviewMode::Data;
        let has_result = preview.result.is_some();
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .when(show_data_actions, |row| {
                row.child(super::table_data_edit_view::insertion::render_add_row_button(
                    preview,
                    self.connection.readonly,
                    preview.request_id.is_some(),
                    cx,
                ))
            })
            .when(show_data_actions && has_result, |row| {
                row.child(self.render_preview_export_action(cx))
            })
            .child(
                Button::new("reload-table-preview")
                    .secondary()
                    .small()
                    .icon(LucideIcon::RefreshCw)
                    .label("Reload")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reload_table_preview();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("back-to-query")
                    .secondary()
                    .small()
                    .icon(LucideIcon::ArrowLeft)
                    .label("Back to query")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_table_preview();
                        cx.notify();
                    })),
            )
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
        let filter_note = preview
            .table_state
            .as_ref()
            .map(|table| {
                let d = table.read(cx).delegate();
                (d.visible_rows_count(), d.total_rows_count())
            })
            .filter(|(vis, tot)| vis != tot)
            .map(|(vis, tot)| format!(" ({vis}/{tot} matching)"))
            .unwrap_or_default();
        format!("Rows {first}–{last} of {}{filter_note}", preview.total_rows)
    };
    let color = if preview.error.is_some() {
        cx.theme().danger
    } else {
        cx.theme().muted_foreground
    };
    let previous_enabled = preview.offset > 0 && preview.request_id.is_none() && !preview.edit.is_pending();
    let next_enabled = preview.offset.saturating_add(preview.page_size) < preview.total_rows
        && preview.request_id.is_none()
        && !preview.edit.is_pending();

    let mut right = div().flex().items_center().gap_1p5();
    if let Some((sel_row, sel_col)) = preview.edit.selected_cell() {
        right = right
            .child(
                Button::new("preview-copy-cell")
                    .ghost()
                    .small()
                    .icon(LucideIcon::Copy)
                    .label("Cell")
                    .on_click(cx.listener(|this, _, _, cx| this.copy_selected_preview_cell(cx))),
            )
            .child(
                Button::new("preview-copy-row")
                    .ghost()
                    .small()
                    .label("Row")
                    .on_click(cx.listener(|this, _, _, cx| this.copy_selected_preview_row(cx))),
            )
            .child(
                Button::new("preview-inspect-cell")
                    .ghost()
                    .small()
                    .icon(LucideIcon::Maximize2)
                    .label("Inspect")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_table_preview_cell_inspector(sel_row, sel_col, window, cx);
                    })),
            )
            .child(
                Button::new("preview-toggle-record")
                    .ghost()
                    .small()
                    .icon(LucideIcon::PanelRight)
                    .label("Record")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = &mut this.table_preview {
                            p.record_inspector_row = if p.record_inspector_row.is_some() {
                                None
                            } else {
                                Some(sel_row)
                            };
                        }
                        cx.notify();
                    })),
            );
    }

    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(tokens::text_caption())
                        .text_color(color)
                        .child(Label::new(label).text_color(color)),
                )
                .child(div().w(px(190.)).child(Input::new(&preview.quick_filter).small())),
        )
        .child(
            right
                .child(
                    Button::new("previous-table-page")
                        .secondary()
                        .small()
                        .icon(LucideIcon::ChevronLeft)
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
                        .small()
                        .icon(LucideIcon::ChevronRight)
                        .label("Next")
                        .disabled(!next_enabled)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.next_table_preview_page();
                            cx.notify();
                        })),
                ),
        )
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
