use db_pro_design_tokens as scale;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    dialog::Cancel,
    label::Label,
    spinner::Spinner,
    table::DataTable,
    ActiveTheme as _, Icon, IconName, Sizable as _,
};
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Styled as _,
    Window,
};

use super::table_data_preview::{TableDataPreview, TablePreviewMode};
use super::table_data_profile_view::render_table_profile_view;
use super::table_matview_refresh_view::render_matview_refresh_body;
use super::table_view_definition_view::render_view_definition_body;
use super::{
    table_data_edit_view::{prepare_editor, render_controls},
    table_data_filter_view::render_table_data_filter,
    table_data_preview,
    table_data_structure_view::render_table_structure,
    QueryWorkbench,
};

impl QueryWorkbench {
    pub(super) fn render_table_data_preview(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.sync_ddl_viewer(window, cx);
        self.sync_staged_sql_preview();
        self.refresh_stale_grid(window, cx);
        let read_only = self.connection.readonly;
        let Some(preview) = self.table_preview.as_mut() else {
            return centered_message("No table selected.", cx.theme().muted_foreground).into_any_element();
        };
        preview.sync_filter_columns(cx);
        prepare_editor(preview, window, cx);
        table_data_preview::ensure_table_state(preview, read_only, window, cx);
        if matches!(
            self.table_preview.as_ref().map(|preview| preview.mode),
            Some(TablePreviewMode::Definition)
        ) {
            self.ensure_view_definition_editor(window, cx);
        }
        if matches!(
            self.table_preview.as_ref().map(|preview| preview.mode),
            Some(TablePreviewMode::Refresh)
        ) {
            self.ensure_matview_refresh(window, cx);
        }

        let mode = self.table_preview.as_ref().map_or(TablePreviewMode::Data, |p| p.mode);
        let header = {
            let preview = self.table_preview.as_ref().expect("checked above");
            self.render_table_view_tabs(preview, cx)
        };
        let body = match mode {
            TablePreviewMode::Profile => {
                let preview = self.table_preview.as_ref().expect("checked above");
                mode_body(
                    header,
                    render_table_profile_view(preview.result.as_ref(), preview.profile_table.as_ref(), cx),
                )
            }
            TablePreviewMode::Ddl => {
                let preview = self.table_preview.as_ref().expect("checked above");
                self.render_table_ddl(preview, header, cx)
            }
            TablePreviewMode::Structure => {
                let preview = self.table_preview.as_ref().expect("checked above");
                mode_body(header, render_table_structure(preview, cx))
            }
            TablePreviewMode::Properties => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(header)
                .child(self.render_table_properties(window, cx))
                .into_any_element(),
            TablePreviewMode::Data | TablePreviewMode::Record => {
                let preview = self.table_preview.as_ref().expect("checked above");
                self.render_preview_data_body(preview, header, cx)
            }
            TablePreviewMode::Definition => {
                let preview = self.table_preview.as_ref().expect("checked above");
                render_view_definition_body(preview, header, read_only, cx)
            }
            TablePreviewMode::Refresh => {
                let preview = self.table_preview.as_ref().expect("checked above");
                render_matview_refresh_body(preview, header, read_only, cx)
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            // The grid and the cell editor inside it bind Escape themselves, ahead of key listeners.
            .capture_action(cx.listener(|this, _: &Cancel, window, cx| {
                let in_grid = this
                    .table_preview
                    .as_ref()
                    .is_some_and(|preview| preview.grid_focused(window, cx));
                if in_grid && this.handle_table_preview_escape() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle_table_preview_key(event, window, cx) {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(body)
            .into_any_element()
    }

    fn render_preview_data_body(
        &self,
        preview: &TableDataPreview,
        header: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = preview.request_id.is_some() || preview.edit.is_pending();
        let filter_bar = render_table_data_filter(&preview.filter, busy, cx);
        let content = if preview.mode == TablePreviewMode::Record {
            self.render_record_view(preview, cx)
        } else {
            self.preview_content(preview, cx)
        };
        let main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(content)
            .child(render_controls(
                preview,
                &self.connection.driver,
                self.connection.readonly,
                &self.referencing_tables(preview),
                cx,
            ))
            .child(self.render_table_footer(preview, cx));
        let side = if self.export_panel_visible() {
            None
        } else {
            match preview.edit.panel() {
                Some(panel) => Some(self.render_row_panel(preview, panel, cx)),
                None => self
                    .table_inspector_open
                    .then(|| self.render_table_inspector(preview, cx)),
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(header)
            .child(self.render_table_toolbar(preview, cx))
            .child(
                div()
                    .px_4()
                    .py_1p5()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(filter_bar),
            )
            .child(div().flex().flex_1().min_h_0().child(main).children(side))
            .into_any_element()
    }

    fn preview_content(&self, preview: &TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        if let Some(error) = &preview.error {
            return render_preview_error(error);
        }
        if preview.request_id.is_some() {
            return centered_loading_preview(cx).into_any_element();
        }
        let Some(table) = preview.table_state.as_ref() else {
            return centered_message("No table data loaded.", cx.theme().muted_foreground).into_any_element();
        };
        // Staged new rows are worth showing even when the filter matches no stored row.
        if table.read(cx).delegate().total_rows_count() == 0 && preview.edit.staged_insert_count() == 0 {
            return render_empty_preview(preview.filter.condition().is_some(), cx);
        }
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(
                DataTable::new(table)
                    .with_size(px(scale::FONT_SIZE_CAPTION + 2. * scale::SPACE_SM))
                    .header_row_height(px(2. * scale::FONT_SIZE_BODY_SM * 1.5))
                    .bordered(false),
            )
            .into_any_element()
    }
}

fn mode_body(header: AnyElement, body: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap_2()
        .child(header)
        .child(body)
        .into_any_element()
}

pub(super) fn render_preview_error(error: &str) -> gpui_kit::AnyElement {
    preview_state(
        Alert::error("table-preview-error", error.to_owned())
            .title("Could not load table rows")
            .max_w(px(560.))
            .into_any_element(),
    )
}

pub(super) fn render_empty_preview(filter_applied: bool, cx: &Context<QueryWorkbench>) -> gpui_kit::AnyElement {
    if !filter_applied {
        return preview_state(
            crate::ui::empty_state(
                Some(
                    Icon::new(IconName::Inbox)
                        .size_5()
                        .text_color(cx.theme().muted_foreground),
                ),
                "This table is empty.",
                "There are no rows to display in this table.",
            )
            .into_any_element(),
        );
    }
    preview_state(
        crate::ui::empty_state(
            Some(Icon::new(LucideIcon::FunnelX).size_5().text_color(cx.theme().blue)),
            "No rows match this filter.",
            "The query succeeded with 0 matching rows. Clear or edit the filter to see more.",
        )
        .child(
            div()
                .flex()
                .justify_center()
                .gap_2()
                .pt_2()
                .child(
                    Button::new("clear-table-filter")
                        .primary()
                        .small()
                        .icon(LucideIcon::FunnelX)
                        .label("Clear filter")
                        .on_click(cx.listener(|this, _, window, cx| this.clear_table_preview_filter(window, cx))),
                )
                .child(
                    Button::new("edit-table-filter")
                        .outline()
                        .small()
                        .icon(LucideIcon::Pencil)
                        .label("Edit filter")
                        .on_click(cx.listener(|this, _, window, cx| this.focus_table_filter(window, cx))),
                ),
        )
        .into_any_element(),
    )
}

#[track_caller]
pub(super) fn centered_message(message: impl Into<String>, color: gpui_kit::gpui::Hsla) -> impl IntoElement {
    div()
        .flex()
        .flex_1()
        .min_h(px(0.))
        .items_center()
        .justify_center()
        .text_color(color)
        .child(Label::new(message.into()).text_color(color))
}

pub(super) fn centered_loading_preview(cx: &Context<QueryWorkbench>) -> impl IntoElement {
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
