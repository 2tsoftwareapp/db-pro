use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    date_picker::DatePicker,
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    input::{Input, Textarea},
    label::Label,
    scroll::ScrollableElement as _,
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
use super::table_data_ddl_view::render_table_ddl_body;
use super::table_data_grid::{navigate_cell, CellMove, RecordNavigation};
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

#[derive(Debug, PartialEq, Eq)]
enum RecordConstraint {
    PrimaryKey,
    ForeignKey,
    NotNull,
}

fn record_constraints(is_pk: bool, is_fk: bool, nullable: bool) -> Vec<RecordConstraint> {
    let mut constraints = Vec::new();
    if is_pk {
        constraints.push(RecordConstraint::PrimaryKey);
    }
    if is_fk {
        constraints.push(RecordConstraint::ForeignKey);
    }
    if !nullable {
        constraints.push(RecordConstraint::NotNull);
    }
    constraints
}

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
            TablePreviewMode::Ddl => {
                let preview = self.table_preview.as_ref().expect("checked above");
                render_table_ddl_body(preview, &self.connection.driver, header, cx)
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
            TablePreviewMode::Data | TablePreviewMode::Record => self.render_preview_data_body(header, cx),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle_table_preview_key(event, window, cx) {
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
        if preview.edit.editing_cell().is_some() {
            preview.edit.cancel_edit();
            return true;
        }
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

    fn handle_table_preview_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        let modifiers = &event.keystroke.modifiers;
        let primary = if cfg!(target_os = "macos") {
            modifiers.platform && !modifiers.control
        } else {
            modifiers.control && !modifiers.platform
        };
        let editing = self
            .table_preview
            .as_ref()
            .is_some_and(|preview| preview.edit.editing_cell().is_some());

        if key.eq_ignore_ascii_case("escape") {
            return self.handle_table_preview_escape();
        }
        if primary && key.eq_ignore_ascii_case("c") {
            self.copy_table_preview_selection(modifiers.shift, cx);
            return true;
        }
        if primary && key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                self.paste_table_preview_cells(&text);
            }
            return true;
        }
        if primary && key.eq_ignore_ascii_case("a") {
            if let Some(preview) = &mut self.table_preview {
                let columns = preview.result.as_ref().map_or(0, |result| result.columns.len());
                let visible_rows = table_data_preview::visible_preview_rows(preview, cx);
                if preview.quick_filter.read(cx).value().trim().is_empty() {
                    preview.selection.select_all(visible_rows.len(), columns);
                } else {
                    preview.selection.select_visible_rows(&visible_rows, columns);
                }
                if let Some(&row) = visible_rows.first().filter(|_| columns > 0) {
                    preview.edit.select_cell(row, 0);
                }
                if let Some(table) = &preview.table_state {
                    let selection = preview.selection.clone();
                    table.update(cx, |table, cx| {
                        table.delegate_mut().set_selection(selection);
                        table.refresh(cx);
                    });
                }
            }
            return true;
        }
        if primary && key.eq_ignore_ascii_case("s") {
            self.apply_table_preview_edits();
            return true;
        }
        if primary && modifiers.shift && key.eq_ignore_ascii_case("n") {
            if let Some(preview) = &mut self.table_preview {
                if let Some((row, column)) = preview.edit.selected_cell() {
                    preview.edit.begin_edit(row, column);
                    self.stage_table_preview_cell_as_null();
                }
            }
            return true;
        }
        if primary && modifiers.shift && key.eq_ignore_ascii_case("r") {
            if let Some(preview) = &mut self.table_preview {
                let mode = if preview.mode == TablePreviewMode::Record {
                    TablePreviewMode::Data
                } else {
                    TablePreviewMode::Record
                };
                self.set_table_preview_mode(mode);
            }
            return true;
        }
        if modifiers.shift && key.eq_ignore_ascii_case("enter") {
            if let Some((row, column)) = self
                .table_preview
                .as_ref()
                .and_then(|preview| preview.edit.editing_cell().or_else(|| preview.edit.selected_cell()))
            {
                self.open_table_preview_cell_inspector(row, column, window, cx);
            }
            return true;
        }
        if !editing && modifiers.shift {
            let movement = match key.to_ascii_lowercase().as_str() {
                "up" => Some(CellMove::Up),
                "down" => Some(CellMove::Down),
                "left" => Some(CellMove::Left),
                "right" => Some(CellMove::Right),
                _ => None,
            };
            if let (Some(movement), Some(preview)) = (movement, self.table_preview.as_mut()) {
                if let Some((row, column)) = preview.edit.selected_cell() {
                    let row_count = preview.result.as_ref().map_or(0, |result| result.rows.len());
                    let column_count = preview.result.as_ref().map_or(0, |result| result.columns.len());
                    if let Some((row, column)) = navigate_cell(row, column, row_count, column_count, movement) {
                        preview.selection.select_cell(row, column, true, false);
                        preview.edit.select_cell(row, column);
                        preview.record_view_row = row;
                        preview.table_state = None;
                    }
                }
                return true;
            }
        }
        if editing && key.eq_ignore_ascii_case("enter") {
            self.stage_table_preview_cell_edit(cx);
            return true;
        }
        if editing && key.eq_ignore_ascii_case("tab") {
            let next = self
                .table_preview
                .as_ref()
                .and_then(|preview| preview.edit.editing_cell());
            self.stage_table_preview_cell_edit(cx);
            if let Some((row, column)) = next {
                let columns = self
                    .table_preview
                    .as_ref()
                    .and_then(|preview| preview.result.as_ref())
                    .map_or(0, |r| r.columns.len());
                let rows = self
                    .table_preview
                    .as_ref()
                    .and_then(|preview| preview.result.as_ref())
                    .map_or(0, |r| r.rows.len());
                let movement = if modifiers.shift {
                    CellMove::Previous
                } else {
                    CellMove::Next
                };
                if let Some(next) = navigate_cell(row, column, rows, columns, movement) {
                    self.select_table_preview_cell(next.0, next.1, cx);
                    self.begin_table_preview_cell_edit();
                }
            }
            return true;
        }
        if !editing && key.eq_ignore_ascii_case("delete") {
            self.toggle_table_preview_selected_row_delete();
            return true;
        }
        if !editing && (key.eq_ignore_ascii_case("enter") || key.eq_ignore_ascii_case("f2")) {
            self.begin_table_preview_cell_edit();
            let _ = window;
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
        let content = if preview.mode == TablePreviewMode::Record {
            self.render_record_view(preview, cx)
        } else {
            self.preview_content(preview, cx)
        };
        let colors = cx.theme().colors;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(header)
            .child(div().flex().flex_col().gap_1p5().px_2().py_1p5().child(filter_bar))
            .child(
                div()
                    .px_2()
                    .py_1()
                    .border_t_1()
                    .border_color(colors.border)
                    .child(status),
            )
            .child(content)
            .child(render_controls(
                preview,
                self.connection.readonly,
                preview.request_id.is_some(),
                cx,
            ))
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

    fn render_record_view(&self, preview: &table_data_preview::TableDataPreview, cx: &mut Context<Self>) -> AnyElement {
        if let Some(error) = &preview.error {
            return render_preview_error(error);
        }
        if preview.request_id.is_some() {
            return centered_loading_preview(cx).into_any_element();
        }
        let result = preview
            .table_state
            .as_ref()
            .map(|table| table.read(cx).delegate().result())
            .or(preview.result.as_ref());
        let Some(result) = result else {
            return centered_message("No table data loaded.", cx.theme().muted_foreground).into_any_element();
        };
        let visible_rows = table_data_preview::visible_preview_rows(preview, cx);
        if visible_rows.is_empty() {
            return render_empty_preview(
                !preview.filter.applied().is_empty() || !preview.quick_filter.read(cx).value().trim().is_empty(),
                cx,
            );
        }
        let display_row = visible_rows
            .iter()
            .position(|&row| row == preview.record_view_row)
            .unwrap_or(0);
        let nav = RecordNavigation::new(display_row, visible_rows.len());
        let staged_cells = preview
            .table_info
            .as_ref()
            .map(|info| preview.edit.staged_cell_coords(result, info))
            .unwrap_or_default();
        let row_index = visible_rows[nav.row()];
        let Some(row) = result.rows.get(row_index) else {
            return centered_message("The selected row is no longer available.", cx.theme().muted_foreground)
                .into_any_element();
        };
        let navigation =
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap_1()
                .py_1()
                .child(
                    Button::new("record-first")
                        .secondary()
                        .label("First")
                        .disabled(nav.first().is_none_or(|target| target == display_row))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(target) = this.table_preview.as_ref().and_then(|preview| {
                                table_data_preview::visible_preview_rows(preview, cx).first().copied()
                            }) {
                                this.select_table_preview_row(target, cx);
                                cx.notify();
                            }
                        })),
                )
                .child(
                    Button::new("record-previous")
                        .secondary()
                        .icon(LucideIcon::ChevronLeft)
                        .label("Prev")
                        .disabled(nav.previous().is_none())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(target) = this.table_preview.as_ref().and_then(|preview| {
                                let rows = table_data_preview::visible_preview_rows(preview, cx);
                                let display = rows.iter().position(|&row| row == preview.record_view_row).unwrap_or(0);
                                RecordNavigation::new(display, rows.len())
                                    .previous()
                                    .and_then(|row| rows.get(row).copied())
                            }) {
                                this.select_table_preview_row(target, cx);
                                cx.notify();
                            }
                        })),
                )
                .child(
                    div()
                        .text_size(tokens::text_body())
                        .font_semibold()
                        .child(Label::new(nav.label())),
                )
                .child(
                    Button::new("record-next")
                        .secondary()
                        .icon(LucideIcon::ChevronRight)
                        .label("Next")
                        .disabled(nav.next().is_none())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(target) = this.table_preview.as_ref().and_then(|preview| {
                                let rows = table_data_preview::visible_preview_rows(preview, cx);
                                let display = rows.iter().position(|&row| row == preview.record_view_row).unwrap_or(0);
                                RecordNavigation::new(display, rows.len())
                                    .next()
                                    .and_then(|row| rows.get(row).copied())
                            }) {
                                this.select_table_preview_row(target, cx);
                                cx.notify();
                            }
                        })),
                )
                .child(
                    Button::new("record-last")
                        .secondary()
                        .label("Last")
                        .disabled(nav.last().is_none_or(|target| target == display_row))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(target) = this.table_preview.as_ref().and_then(|preview| {
                                table_data_preview::visible_preview_rows(preview, cx).last().copied()
                            }) {
                                this.select_table_preview_row(target, cx);
                                cx.notify();
                            }
                        })),
                );
        let mut fields = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scrollbar()
            .border_t_1()
            .border_color(cx.theme().border);
        for (column_index, (column, cell)) in result.columns.iter().zip(row).enumerate() {
            let is_pk = preview
                .table_info
                .as_ref()
                .and_then(|info| info.primary_key.as_ref())
                .is_some_and(|columns| columns.contains(&column.name));
            let is_fk = preview.table_info.as_ref().is_some_and(|info| {
                info.foreign_keys
                    .iter()
                    .any(|foreign_key| foreign_key.from_columns.contains(&column.name))
            });
            let mut field_type = div()
                .w(px(160.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_1()
                .text_size(tokens::text_badge());
            for constraint in record_constraints(is_pk, is_fk, column.nullable) {
                let (label, foreground, background) = match constraint {
                    RecordConstraint::PrimaryKey => ("PK", cx.theme().warning_foreground, cx.theme().warning),
                    RecordConstraint::ForeignKey => ("FK", cx.theme().accent_foreground, cx.theme().accent),
                    RecordConstraint::NotNull => ("NOT NULL", cx.theme().secondary_foreground, cx.theme().secondary),
                };
                field_type = field_type.child(
                    div()
                        .px_1()
                        .rounded(tokens::radius_xs())
                        .bg(background)
                        .child(Label::new(label).text_color(foreground)),
                );
            }
            let cell_value = if *cell == db_pro_protocol::UiCell::Null {
                div()
                    .italic()
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new("NULL").text_color(cx.theme().muted_foreground))
                    .into_any_element()
            } else {
                div()
                    .child(Label::new(table_data_preview::preview_cell_text(cell)))
                    .into_any_element()
            };
            let value = if preview.edit.editing_cell() == Some((row_index, column_index)) {
                if let Some(editor) = preview.edit.input_editor() {
                    match preview.edit.editor_hint() {
                        super::table_data_edit::values::CellEditorHint::Boolean => {
                            let true_editor = editor.clone();
                            let false_editor = editor.clone();
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new(format!("record-bool-true-{column_index}"))
                                        .secondary()
                                        .small()
                                        .label("true")
                                        .on_click(cx.listener(move |_, _, window, cx| {
                                            true_editor.update(cx, |input, cx| input.set_value("true", window, cx));
                                        })),
                                )
                                .child(
                                    Button::new(format!("record-bool-false-{column_index}"))
                                        .secondary()
                                        .small()
                                        .label("false")
                                        .on_click(cx.listener(move |_, _, window, cx| {
                                            false_editor.update(cx, |input, cx| input.set_value("false", window, cx));
                                        })),
                                )
                                .into_any_element()
                        }
                        super::table_data_edit::values::CellEditorHint::Enum => {
                            let labels = preview
                                .table_info
                                .as_ref()
                                .and_then(|info| info.columns.get(column_index))
                                .map(|column| column.enum_labels.as_slice())
                                .unwrap_or_default();
                            let mut choices = div().flex().items_center().gap_1().overflow_x_hidden();
                            for (choice_index, label) in labels.iter().enumerate() {
                                let editor = editor.clone();
                                let label_value = label.clone();
                                choices = choices.child(
                                    Button::new(format!("record-enum-{column_index}-{choice_index}"))
                                        .secondary()
                                        .small()
                                        .label(label.clone())
                                        .on_click(cx.listener(move |_, _, window, cx| {
                                            editor.update(cx, |input, cx| {
                                                input.set_value(label_value.clone(), window, cx)
                                            });
                                        })),
                                );
                            }
                            choices.into_any_element()
                        }
                        super::table_data_edit::values::CellEditorHint::Date
                        | super::table_data_edit::values::CellEditorHint::DateTime => {
                            let is_datetime =
                                preview.edit.editor_hint() == super::table_data_edit::values::CellEditorHint::DateTime;
                            let mut editor_row = div().flex().items_center().gap_1().child(Input::new(editor).w_full());
                            if let Some(picker) = preview.edit.date_picker() {
                                editor_row = editor_row.child(DatePicker::new(picker).small());
                            }
                            let editor = editor.clone();
                            editor_row = editor_row.child(
                                Button::new(format!("record-date-now-{column_index}"))
                                    .secondary()
                                    .small()
                                    .label(if is_datetime { "Now" } else { "Today" })
                                    .on_click(cx.listener(move |_, _, window, cx| {
                                        let value = if is_datetime {
                                            super::table_data_edit::values::now_iso_timestamp()
                                        } else {
                                            super::table_data_edit::values::today_iso_date()
                                        };
                                        editor.update(cx, |input, cx| input.set_value(value, window, cx));
                                    })),
                            );
                            editor_row.into_any_element()
                        }
                        _ => Input::new(editor).w_full().into_any_element(),
                    }
                } else if let Some(editor) = preview.edit.binary_editor() {
                    Textarea::new(editor).h(px(96.)).w_full().into_any_element()
                } else {
                    cell_value
                }
            } else {
                Button::new(format!("record-value-{row_index}-{column_index}"))
                    .ghost()
                    .small()
                    .w_full()
                    .child(div().w_full().flex().justify_start().child(cell_value))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_table_preview_cell(row_index, column_index, cx);
                        cx.notify();
                    }))
                    .into_any_element()
            };
            let selected = preview.selection.contains(row_index, column_index);
            let field = div()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .min_h(px(36.))
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .w(px(180.))
                        .flex_shrink_0()
                        .font_semibold()
                        .child(Label::new(column.name.clone())),
                )
                .child(
                    div()
                        .w(px(130.))
                        .flex_shrink_0()
                        .child(Label::new(column.data_type.clone())),
                )
                .child(field_type)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .when(selected, |cell| {
                            cell.border_1()
                                .border_color(cx.theme().accent)
                                .bg(cx.theme().accent.alpha(0.10))
                        })
                        .child(value),
                )
                .when(staged_cells.contains(&(row_index, column_index)), |field| {
                    field.border_l_2().border_color(cx.theme().accent)
                });
            fields = fields.child(field);
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(navigation)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_1()
                    .text_size(tokens::text_badge())
                    .text_color(cx.theme().muted_foreground)
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(div().w(px(180.)).flex_shrink_0().child("Field"))
                    .child(div().w(px(130.)).flex_shrink_0().child("Type"))
                    .child(div().w(px(160.)).flex_shrink_0().child("Constraints"))
                    .child(div().flex_1().child("Value")),
            )
            .child(fields)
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
        let busy = preview.request_id.is_some()
            || preview.table_info_request.is_some()
            || preview.ddl_request.is_some()
            || preview.edit.is_pending();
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
                    .loading(busy)
                    .label("Reload")
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reload_table_preview();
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
            );
    }
    if preview.result.is_some() {
        let target_row = preview.edit.selected_cell().map_or(0, |(row, _)| row);
        let record_active = preview.record_inspector_row.is_some();
        right = right.child(
            Button::new("preview-toggle-record")
                .ghost()
                .small()
                .icon(LucideIcon::PanelRight)
                .label("Record")
                .when(record_active, |btn| btn.text_color(cx.theme().primary))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(p) = &mut this.table_preview {
                        p.record_inspector_row = if p.record_inspector_row.is_some() {
                            None
                        } else {
                            Some(target_row)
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
                .when(preview.total_rows > preview.page_size, |right| {
                    right.child(
                        div()
                            .text_size(tokens::text_badge())
                            .text_color(cx.theme().muted_foreground)
                            .child("Page"),
                    )
                })
                .when(preview.total_rows > preview.page_size, |right| {
                    right.child(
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
                })
                .when(preview.total_rows > preview.page_size, |right| {
                    right.child(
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
                    )
                }),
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

#[cfg(test)]
#[path = "tests/table_data_preview_view_tests.rs"]
mod tests;
