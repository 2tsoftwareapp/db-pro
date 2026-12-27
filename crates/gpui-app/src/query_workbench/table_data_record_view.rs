//! Record mode of the table data preview: one row shown as a list of editable fields.

use crate::ui::keyed_label;
use crate::ui::scoped;
use db_pro_protocol::{UiCell, UiColumn, UiQueryResult};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    date_picker::DatePicker,
    input::{Input, InputState, Textarea},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, Entity, IntoElement, ParentElement as _, Styled as _};

use super::table_data_edit::values::{now_iso_timestamp, now_zoned_timestamp, today_iso_date, CellEditorHint};
use super::table_data_grid::RecordNavigation;
use super::table_data_preview::{self, TableDataPreview};
use super::table_data_preview_view::{
    centered_loading_preview, centered_message, render_empty_preview, render_preview_error,
};
use super::QueryWorkbench;
use crate::app::tokens;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecordStep {
    First,
    Previous,
    Next,
    Last,
}

impl RecordStep {
    fn target(self, navigation: RecordNavigation) -> Option<usize> {
        match self {
            Self::First => navigation.first(),
            Self::Previous => navigation.previous(),
            Self::Next => navigation.next(),
            Self::Last => navigation.last(),
        }
    }

    fn button(self) -> Button {
        match self {
            Self::First => Button::new("record-first").label("First"),
            Self::Previous => Button::new("record-previous")
                .icon(LucideIcon::ChevronLeft)
                .label("Prev"),
            Self::Next => Button::new("record-next").icon(LucideIcon::ChevronRight).label("Next"),
            Self::Last => Button::new("record-last").label("Last"),
        }
    }
}

struct RecordField<'a> {
    preview: &'a TableDataPreview,
    column: &'a UiColumn,
    cell: &'a UiCell,
    row_index: usize,
    column_index: usize,
    staged: bool,
}

impl QueryWorkbench {
    pub(super) fn render_record_view(&self, preview: &TableDataPreview, cx: &Context<Self>) -> AnyElement {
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
                preview.filter.condition().is_some() || !preview.quick_filter.read(cx).value().trim().is_empty(),
                cx,
            );
        }
        let navigation = record_navigation(preview, &visible_rows);
        let row_index = visible_rows[navigation.row()];
        let Some(row) = result.rows.get(row_index) else {
            return centered_message("The selected row is no longer available.", cx.theme().muted_foreground)
                .into_any_element();
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(render_record_navigation(navigation, cx))
            .child(render_record_header(cx))
            .child(render_record_fields(preview, result, (row_index, row), cx))
            .into_any_element()
    }

    fn step_record(&mut self, step: RecordStep, cx: &mut Context<Self>) {
        let target = self.table_preview.as_ref().and_then(|preview| {
            let rows = table_data_preview::visible_preview_rows(preview, cx);
            step.target(record_navigation(preview, &rows))
                .and_then(|row| rows.get(row).copied())
        });
        if let Some(target) = target {
            self.select_table_preview_row(target, cx);
            cx.notify();
        }
    }
}

fn record_navigation(preview: &TableDataPreview, visible_rows: &[usize]) -> RecordNavigation {
    let display_row = visible_rows
        .iter()
        .position(|&row| row == preview.record_view_row)
        .unwrap_or(0);
    RecordNavigation::new(display_row, visible_rows.len())
}

fn render_record_navigation(navigation: RecordNavigation, cx: &Context<QueryWorkbench>) -> AnyElement {
    let step_button = |step: RecordStep| {
        let target = step.target(navigation).filter(|&row| row != navigation.row());
        step.button()
            .secondary()
            .disabled(target.is_none())
            .on_click(cx.listener(move |this, _, _, cx| this.step_record(step, cx)))
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap_1()
        .py_1()
        .child(step_button(RecordStep::First))
        .child(step_button(RecordStep::Previous))
        .child(
            div()
                .text_size(tokens::text_body())
                .font_semibold()
                .child(Label::new(navigation.label())),
        )
        .child(step_button(RecordStep::Next))
        .child(step_button(RecordStep::Last))
        .into_any_element()
}

fn render_record_header(cx: &Context<QueryWorkbench>) -> AnyElement {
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
        .child(field_name_cell().child("Field"))
        .child(field_type_cell().child("Type"))
        .child(field_constraints_cell().child("Constraints"))
        .child(div().flex_1().child("Value"))
        .into_any_element()
}

fn field_name_cell() -> gpui_kit::Div {
    div().w(px(180.)).flex_shrink_0()
}

fn field_type_cell() -> gpui_kit::Div {
    div().w(px(130.)).flex_shrink_0()
}

fn field_constraints_cell() -> gpui_kit::Div {
    div().w(px(160.)).flex_shrink_0()
}

fn render_record_fields(
    preview: &TableDataPreview,
    result: &UiQueryResult,
    (row_index, row): (usize, &Vec<UiCell>),
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    let staged_cells = preview
        .table_info
        .as_ref()
        .map(|info| preview.edit.staged_cell_coords(result, info))
        .unwrap_or_default();
    let fields = result
        .columns
        .iter()
        .zip(row)
        .enumerate()
        .map(|(column_index, (column, cell))| {
            let field = RecordField {
                preview,
                column,
                cell,
                row_index,
                column_index,
                staged: staged_cells.contains(&(row_index, column_index)),
            };
            scoped(("record-field", column_index), render_record_field(&field, cx))
        });
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scrollbar()
        .border_t_1()
        .border_color(cx.theme().border)
        .children(fields)
        .into_any_element()
}

fn render_record_field(field: &RecordField<'_>, cx: &Context<QueryWorkbench>) -> AnyElement {
    let selected = field.preview.selection.contains(field.row_index, field.column_index);
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .min_h(px(36.))
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            field_name_cell()
                .font_semibold()
                .child(Label::new(field.column.name.clone())),
        )
        .child(field_type_cell().child(Label::new(field.column.data_type.clone())))
        .child(render_field_constraints(field, cx))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .when(selected, |cell| {
                    cell.border_1()
                        .border_color(cx.theme().accent)
                        .bg(cx.theme().accent.alpha(0.10))
                })
                .child(render_field_value(field, cx)),
        )
        .when(field.staged, |row| row.border_l_2().border_color(cx.theme().accent))
        .into_any_element()
}

fn render_field_constraints(field: &RecordField<'_>, cx: &Context<QueryWorkbench>) -> AnyElement {
    let name = &field.column.name;
    let info = field.preview.table_info.as_ref();
    let is_pk = info
        .and_then(|info| info.primary_key.as_ref())
        .is_some_and(|columns| columns.contains(name));
    let is_fk = info.is_some_and(|info| {
        info.foreign_keys
            .iter()
            .any(|foreign_key| foreign_key.from_columns.contains(name))
    });
    let badges = record_constraints(is_pk, is_fk, field.column.nullable)
        .into_iter()
        .map(|constraint| {
            let (label, foreground, background) = match constraint {
                RecordConstraint::PrimaryKey => ("PK", cx.theme().warning_foreground, cx.theme().warning),
                RecordConstraint::ForeignKey => ("FK", cx.theme().accent_foreground, cx.theme().accent),
                RecordConstraint::NotNull => ("NOT NULL", cx.theme().secondary_foreground, cx.theme().secondary),
            };
            div()
                .px_1()
                .rounded(tokens::radius_xs())
                .bg(background)
                .child(keyed_label(label).text_color(foreground))
        });
    field_constraints_cell()
        .flex()
        .items_center()
        .gap_1()
        .text_size(tokens::text_badge())
        .children(badges)
        .into_any_element()
}

fn render_field_value(field: &RecordField<'_>, cx: &Context<QueryWorkbench>) -> AnyElement {
    let (row, column) = (field.row_index, field.column_index);
    let edit = &field.preview.edit;
    if edit.editing_cell() != Some((row, column)) {
        return Button::new(format!("record-value-{row}-{column}"))
            .ghost()
            .small()
            .w_full()
            .child(
                div()
                    .w_full()
                    .flex()
                    .justify_start()
                    .child(render_field_text(field.cell, cx)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_table_preview_cell(row, column, cx);
                cx.notify();
            }))
            .into_any_element();
    }
    if let Some(editor) = edit.input_editor() {
        return render_field_editor(field, editor, cx);
    }
    if let Some(editor) = edit.binary_editor() {
        return Textarea::new(editor).h(px(96.)).w_full().into_any_element();
    }
    render_field_text(field.cell, cx)
}

fn render_field_text(cell: &UiCell, cx: &Context<QueryWorkbench>) -> AnyElement {
    if *cell == UiCell::Null {
        return div()
            .italic()
            .text_color(cx.theme().muted_foreground)
            .child(Label::new("NULL").text_color(cx.theme().muted_foreground))
            .into_any_element();
    }
    div()
        .child(Label::new(table_data_preview::preview_cell_text(cell)))
        .into_any_element()
}

fn render_field_editor(
    field: &RecordField<'_>,
    editor: &Entity<InputState>,
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    match field.preview.edit.editor_hint() {
        CellEditorHint::Boolean => render_boolean_editor(field, editor, cx),
        CellEditorHint::Enum => render_enum_editor(field, editor, cx),
        CellEditorHint::Date => render_date_editor(field, editor, ("Today", today_iso_date), cx),
        CellEditorHint::DateTime => render_date_editor(field, editor, ("Now", now_iso_timestamp), cx),
        CellEditorHint::ZonedDateTime => render_date_editor(field, editor, ("Now", now_zoned_timestamp), cx),
        CellEditorHint::Plain | CellEditorHint::Json | CellEditorHint::Binary => {
            Input::new(editor).w_full().into_any_element()
        }
    }
}

fn render_boolean_editor(
    field: &RecordField<'_>,
    editor: &Entity<InputState>,
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    let column = field.column_index;
    div()
        .flex()
        .items_center()
        .gap_1()
        .children(["true", "false"].map(|value| {
            let id = format!("record-bool-{value}-{column}");
            set_value_button(id, value.to_owned(), editor, cx)
        }))
        .into_any_element()
}

fn render_enum_editor(
    field: &RecordField<'_>,
    editor: &Entity<InputState>,
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    let column = field.column_index;
    let labels = field
        .preview
        .table_info
        .as_ref()
        .and_then(|info| info.columns.get(column))
        .map(|column| column.enum_labels.as_slice())
        .unwrap_or_default();
    div()
        .flex()
        .items_center()
        .gap_1()
        .overflow_x_hidden()
        .children(labels.iter().enumerate().map(|(choice, label)| {
            let id = format!("record-enum-{column}-{choice}");
            set_value_button(id, label.clone(), editor, cx)
        }))
        .into_any_element()
}

fn set_value_button(id: String, value: String, editor: &Entity<InputState>, cx: &Context<QueryWorkbench>) -> Button {
    let editor = editor.clone();
    Button::new(id)
        .secondary()
        .small()
        .label(value.clone())
        .on_click(cx.listener(move |_, _, window, cx| {
            editor.update(cx, |input, cx| input.set_value(value.clone(), window, cx));
        }))
}

fn render_date_editor(
    field: &RecordField<'_>,
    editor: &Entity<InputState>,
    (label, current_value): (&'static str, fn() -> String),
    cx: &Context<QueryWorkbench>,
) -> AnyElement {
    let input = editor.clone();
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(Input::new(editor).w_full())
        .children(
            field
                .preview
                .edit
                .date_picker()
                .map(|picker| DatePicker::new(picker).small()),
        )
        .child(
            Button::new(format!("record-date-now-{}", field.column_index))
                .secondary()
                .small()
                .label(label)
                .on_click(cx.listener(move |_, _, window, cx| {
                    input.update(cx, |input, cx| input.set_value(current_value(), window, cx));
                })),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/table_data_record_view_tests.rs"]
mod tests;
