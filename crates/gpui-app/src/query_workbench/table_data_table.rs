use crate::app::tokens;
use std::collections::HashSet;

use db_pro_protocol::{UiCell, UiQueryResult, UiTableDataSort, UiTableInfo};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    date_picker::DatePicker,
    input::{Input, InputState, Textarea, TextareaState},
    label::Label,
    menu::{PopupMenu, PopupMenuItem},
    table::{Column, ColumnSort, TableDelegate, TableState},
    ActiveTheme as _, Sizable as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, TextAlign,
    WeakEntity, Window,
};

use super::results_view::{is_numeric_column, render_typed_grid_cell, row_matches_filter};
use super::table_data_grid::GridSelection;
use super::QueryWorkbench;

pub(super) struct TableDataRows {
    result: UiQueryResult,
    sort: Option<UiTableDataSort>,
    workbench: WeakEntity<QueryWorkbench>,
    pk_columns: HashSet<String>,
    fk_columns: HashSet<String>,
    generated_columns: HashSet<String>,
    staged_cells: HashSet<(usize, usize)>,
    deleted_rows: HashSet<usize>,
    inserted_rows: Vec<Vec<UiCell>>,
    selection: GridSelection,
    editing_cell: Option<(usize, usize)>,
    editor: Option<Entity<InputState>>,
    binary_editor: Option<Entity<TextareaState>>,
    editor_hint: super::table_data_edit::values::CellEditorHint,
    enum_labels: Vec<String>,
    date_picker: Option<Entity<gpui_kit::component::date_picker::DatePickerState>>,
    editing_invalid: bool,
    filter: String,
    visible_indices: Option<Vec<usize>>,
}

pub(super) struct TableDataRowsParams<'a> {
    pub(super) result: UiQueryResult,
    pub(super) sort: Option<UiTableDataSort>,
    pub(super) workbench: WeakEntity<QueryWorkbench>,
    pub(super) table_info: Option<&'a UiTableInfo>,
    pub(super) staged_cells: HashSet<(usize, usize)>,
    pub(super) deleted_rows: HashSet<usize>,
    pub(super) inserted_rows: Vec<Vec<UiCell>>,
    pub(super) selection: GridSelection,
    pub(super) editing_cell: Option<(usize, usize)>,
    pub(super) editor: Option<Entity<InputState>>,
    pub(super) binary_editor: Option<Entity<TextareaState>>,
    pub(super) editor_hint: super::table_data_edit::values::CellEditorHint,
    pub(super) date_picker: Option<Entity<gpui_kit::component::date_picker::DatePickerState>>,
    pub(super) editing_invalid: bool,
}

impl TableDataRows {
    pub(super) fn new(params: TableDataRowsParams<'_>) -> Self {
        let TableDataRowsParams {
            result,
            sort,
            workbench,
            table_info,
            staged_cells,
            deleted_rows,
            inserted_rows,
            selection,
            editing_cell,
            editor,
            binary_editor,
            editor_hint,
            date_picker,
            editing_invalid,
        } = params;
        let pk_columns = table_info
            .and_then(|info| info.primary_key.as_ref())
            .map(|cols| cols.iter().cloned().collect())
            .unwrap_or_default();
        let fk_columns = table_info
            .map(|info| {
                info.foreign_keys
                    .iter()
                    .flat_map(|fk| fk.from_columns.iter().cloned())
                    .collect()
            })
            .unwrap_or_default();
        let generated_columns = table_info
            .map(|info| {
                info.columns
                    .iter()
                    .filter(|column| column.is_generated || column.is_identity)
                    .map(|column| column.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        let enum_labels = editing_cell
            .and_then(|(_, column)| table_info?.columns.get(column))
            .map(|column| column.enum_labels.clone())
            .unwrap_or_default();
        Self {
            result,
            sort,
            workbench,
            pk_columns,
            fk_columns,
            generated_columns,
            staged_cells,
            deleted_rows,
            inserted_rows,
            selection,
            editing_cell,
            editor,
            binary_editor,
            editor_hint,
            enum_labels,
            date_picker,
            editing_invalid,
            filter: String::new(),
            visible_indices: None,
        }
    }

    pub(super) fn set_filter(&mut self, query: &str) {
        self.filter = query.trim().to_ascii_lowercase();
        if self.filter.is_empty() {
            self.visible_indices = None;
            return;
        }
        let needle = &self.filter;
        let indices: Vec<usize> = self
            .result
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row_matches_filter(row, needle))
            .map(|(idx, _)| idx)
            .collect();
        self.visible_indices = Some(indices);
    }

    pub(super) fn actual_row_index(&self, display_row: usize) -> Option<usize> {
        if display_row >= self.visible_rows_count() {
            return None;
        }
        if let Some(visible) = &self.visible_indices {
            return visible.get(display_row).copied();
        }
        (display_row < self.result.rows.len()).then_some(display_row)
    }

    pub(super) fn total_rows_count(&self) -> usize {
        self.result.rows.len()
    }

    pub(super) fn visible_rows_count(&self) -> usize {
        self.visible_indices.as_ref().map_or(self.result.rows.len(), Vec::len)
    }

    pub(super) fn result(&self) -> &UiQueryResult {
        &self.result
    }

    pub(super) fn set_selection(&mut self, selection: GridSelection) {
        self.selection = selection;
    }
}

impl TableDelegate for TableDataRows {
    fn columns_count(&self, _: &App) -> usize {
        self.result.columns.len() + 1
    }

    fn rows_count(&self, _: &App) -> usize {
        self.visible_rows_count() + self.inserted_rows.len()
    }

    fn column(&self, index: usize, _: &App) -> Column {
        if index == 0 {
            let mut column = Column::new("row-state", "#");
            column.width = px(44.);
            return column;
        }
        let Some(column) = self.result.columns.get(index - 1) else {
            return Column::new(format!("column-{index}"), "Column");
        };
        let sort = self
            .sort
            .as_ref()
            .filter(|sort| sort.column == column.name)
            .map(|sort| {
                if sort.descending {
                    ColumnSort::Descending
                } else {
                    ColumnSort::Ascending
                }
            })
            .unwrap_or(ColumnSort::Default);
        let is_pk = self.pk_columns.contains(&column.name);
        let is_fk = self.fk_columns.contains(&column.name);
        let label = match (is_pk, is_fk) {
            (true, true) => format!("{} · PK/FK · {}", column.name, column.data_type),
            (true, false) => format!("{} · PK · {}", column.name, column.data_type),
            (false, true) => format!("{} · FK · {}", column.name, column.data_type),
            (false, false) => format!("{} · {}", column.name, column.data_type),
        };
        let label_width = (label.chars().count() as f32 * 8.5 + 48.0).clamp(140.0, 280.0);
        let mut column = Column::new(format!("column-{index}"), label).sort(sort);
        column.width = px(label_width);
        if is_numeric_column(&self.result.columns[index - 1].data_type) {
            column.align = TextAlign::Right;
        }
        column
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let row = div().id(("table-data-row", row_ix));
        if let Some(inserted_row) = row_ix.checked_sub(self.visible_rows_count()) {
            return if inserted_row < self.inserted_rows.len() {
                row.bg(cx.theme().success.alpha(0.10))
            } else {
                row
            };
        }
        let actual_row = self.actual_row_index(row_ix).unwrap_or(row_ix);
        if self.deleted_rows.contains(&actual_row) {
            row.bg(cx.theme().danger.alpha(0.10))
        } else if self.selection.rows().contains(&actual_row) {
            row.bg(cx.theme().accent.alpha(0.08))
        } else {
            row
        }
    }

    fn perform_sort(
        &mut self,
        column_index: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let Some(column) = column_index
            .checked_sub(1)
            .and_then(|index| self.result.columns.get(index))
            .map(|column| column.name.clone())
        else {
            return;
        };
        let sort = match sort {
            ColumnSort::Ascending => Some(UiTableDataSort {
                column,
                descending: false,
            }),
            ColumnSort::Descending => Some(UiTableDataSort {
                column,
                descending: true,
            }),
            ColumnSort::Default => None,
        };
        if let Some(workbench) = self.workbench.upgrade() {
            workbench.update(cx, |workbench, _| workbench.sort_table_preview(sort));
        }
    }

    fn context_menu(
        &mut self,
        _row_ix: usize,
        menu: PopupMenu,
        _: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> PopupMenu {
        let copy = self.workbench.clone();
        let copy_headers = self.workbench.clone();
        let paste = self.workbench.clone();
        let edit = self.workbench.clone();
        let set_null = self.workbench.clone();
        let inspect = self.workbench.clone();
        let delete = self.workbench.clone();
        let refresh = self.workbench.clone();
        let filter = self.workbench.clone();
        let duplicate = self.workbench.clone();
        menu.item(PopupMenuItem::new("Copy").on_click(move |_, _, cx| {
            if let Some(workbench) = copy.upgrade() {
                workbench.update(cx, |this, cx| this.copy_table_preview_selection(false, cx));
            }
        }))
        .item(PopupMenuItem::new("Copy with headers").on_click(move |_, _, cx| {
            if let Some(workbench) = copy_headers.upgrade() {
                workbench.update(cx, |this, cx| this.copy_table_preview_selection(true, cx));
            }
        }))
        .item(PopupMenuItem::new("Paste").on_click(move |_, _, cx| {
            let text = cx.read_from_clipboard().and_then(|item| item.text());
            if let (Some(workbench), Some(text)) = (paste.upgrade(), text) {
                workbench.update(cx, |this, _| this.paste_table_preview_cells(&text));
            }
        }))
        .separator()
        .item(PopupMenuItem::new("Edit cell").on_click(move |_, _, cx| {
            if let Some(workbench) = edit.upgrade() {
                workbench.update(cx, |this, _| this.begin_table_preview_cell_edit());
            }
        }))
        .item(PopupMenuItem::new("Set NULL").on_click(move |_, _, cx| {
            if let Some(workbench) = set_null.upgrade() {
                workbench.update(cx, |this, _| {
                    if let Some(preview) = &mut this.table_preview {
                        if let Some((row, column)) = preview.edit.selected_cell() {
                            preview.edit.begin_edit(row, column);
                        }
                    }
                    this.stage_table_preview_cell_as_null();
                });
            }
        }))
        .item(PopupMenuItem::new("Set DEFAULT").disabled(true))
        .item(
            PopupMenuItem::new("Open value inspector").on_click(move |_, window, cx| {
                if let Some(workbench) = inspect.upgrade() {
                    workbench.update(cx, |this, cx| {
                        if let Some((row, column)) = this
                            .table_preview
                            .as_ref()
                            .and_then(|preview| preview.edit.selected_cell())
                        {
                            this.open_table_preview_cell_inspector(row, column, window, cx);
                        }
                    });
                }
            }),
        )
        .separator()
        .item(
            PopupMenuItem::new("Filter by this value (=)").on_click(move |_, _, cx| {
                if let Some(workbench) = filter.upgrade() {
                    workbench.update(cx, |this, cx| {
                        this.filter_table_preview_by_selected_value();
                        cx.notify();
                    });
                }
            }),
        )
        .item(PopupMenuItem::new("Duplicate row").on_click(move |_, window, cx| {
            if let Some(workbench) = duplicate.upgrade() {
                workbench.update(cx, |this, cx| {
                    this.duplicate_selected_table_preview_row(window, cx);
                    cx.notify();
                });
            }
        }))
        .item(PopupMenuItem::new("Delete row(s)").danger().on_click(move |_, _, cx| {
            if let Some(workbench) = delete.upgrade() {
                workbench.update(cx, |this, _| this.toggle_table_preview_selected_row_delete());
            }
        }))
        .item(PopupMenuItem::new("Refresh").on_click(move |_, _, cx| {
            if let Some(workbench) = refresh.upgrade() {
                workbench.update(cx, |this, cx| {
                    this.reload_table_preview();
                    cx.notify();
                });
            }
        }))
    }

    fn render_td(
        &mut self,
        row_index: usize,
        column_index: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        if row_index >= self.visible_rows_count() {
            let Some(row) = self.inserted_rows.get(row_index - self.visible_rows_count()) else {
                return gpui_kit::div().into_any_element();
            };
            if column_index == 0 {
                return div()
                    .w_full()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(cx.theme().success)
                    .child(Label::new("+"))
                    .into_any_element();
            }
            return row
                .get(column_index - 1)
                .map(|cell| render_typed_grid_cell(cell, cx))
                .unwrap_or_else(|| gpui_kit::div().into_any_element());
        }
        let Some(actual_row) = self.actual_row_index(row_index) else {
            return gpui_kit::div().into_any_element();
        };
        if column_index == 0 {
            let deleted = self.deleted_rows.contains(&actual_row);
            let modified = self.staged_cells.iter().any(|(row, _)| *row == actual_row);
            let row_number = actual_row + 1;
            let state = if deleted {
                "−"
            } else if modified {
                "•"
            } else {
                ""
            };
            return div()
                .w_full()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .gap_1()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().muted_foreground)
                .child(Label::new(row_number.to_string()))
                .child(Label::new(state.to_owned()).text_color(cx.theme().accent))
                .into_any_element();
        }
        let data_column = column_index - 1;
        if self.editing_cell == Some((actual_row, data_column)) {
            if let Some(editor) = self.editor.as_ref() {
                let workbench = self.workbench.clone();
                let mut inline = div()
                    .w_full()
                    .h_full()
                    .border_1()
                    .border_color(if self.editing_invalid {
                        cx.theme().danger
                    } else {
                        cx.theme().accent
                    })
                    .child(
                        if self.editor_hint == super::table_data_edit::values::CellEditorHint::Boolean {
                            let true_editor = editor.clone();
                            let false_editor = editor.clone();
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("inline-bool-true")
                                        .secondary()
                                        .small()
                                        .label("true")
                                        .on_click(cx.listener(move |_, _, window, cx| {
                                            true_editor.update(cx, |input, cx| input.set_value("true", window, cx));
                                        })),
                                )
                                .child(
                                    Button::new("inline-bool-false")
                                        .secondary()
                                        .small()
                                        .label("false")
                                        .on_click(cx.listener(move |_, _, window, cx| {
                                            false_editor.update(cx, |input, cx| input.set_value("false", window, cx));
                                        })),
                                )
                                .into_any_element()
                        } else if self.editor_hint == super::table_data_edit::values::CellEditorHint::Enum {
                            let mut choices = div().flex().items_center().gap_1().overflow_x_hidden();
                            for (index, label) in self.enum_labels.iter().enumerate() {
                                let editor = editor.clone();
                                let label_value = label.clone();
                                choices = choices.child(
                                    Button::new(format!("inline-enum-{index}"))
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
                        } else {
                            Input::new(editor).w_full().into_any_element()
                        },
                    );
                if let Some(picker) = self.date_picker.as_ref() {
                    inline = inline.child(DatePicker::new(picker).small());
                    if matches!(
                        self.editor_hint,
                        super::table_data_edit::values::CellEditorHint::Date
                            | super::table_data_edit::values::CellEditorHint::DateTime
                    ) {
                        let editor = editor.clone();
                        let is_datetime = self.editor_hint == super::table_data_edit::values::CellEditorHint::DateTime;
                        inline = inline.child(
                            Button::new("inline-date-now")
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
                    }
                }
                if let Some(binary) = self.binary_editor.as_ref() {
                    inline = inline.child(Textarea::new(binary).h(px(96.)).w_full());
                }
                let inline = inline
                    .on_key_down(cx.listener(move |_, event: &gpui_kit::KeyDownEvent, _, cx| {
                        if event.keystroke.key.eq_ignore_ascii_case("enter") {
                            if let Some(workbench) = workbench.upgrade() {
                                workbench.update(cx, |workbench, cx| workbench.stage_table_preview_cell_edit(cx));
                            }
                            cx.stop_propagation();
                        } else if event.keystroke.key.eq_ignore_ascii_case("escape") {
                            if let Some(workbench) = workbench.upgrade() {
                                workbench.update(cx, |workbench, _| {
                                    if let Some(preview) = &mut workbench.table_preview {
                                        preview.edit.cancel_edit();
                                        preview.table_state = None;
                                    }
                                });
                            }
                            cx.stop_propagation();
                        }
                    }))
                    .into_any_element();
                return inline;
            }
            if let Some(binary) = self.binary_editor.as_ref() {
                return Textarea::new(binary).h(px(96.)).w_full().into_any_element();
            }
        }
        let Some(cell) = self.result.rows.get(actual_row).and_then(|row| row.get(data_column)) else {
            return gpui_kit::div().into_any_element();
        };
        let is_dirty = self.staged_cells.contains(&(actual_row, data_column));
        let is_selected = self.selection.contains(actual_row, data_column);
        let read_only = self.pk_columns.is_empty()
            || self
                .result
                .columns
                .get(data_column)
                .is_some_and(|column| self.generated_columns.contains(&column.name));
        let rendered = if read_only {
            div()
                .text_color(cx.theme().muted_foreground)
                .child(render_typed_grid_cell(cell, cx))
                .into_any_element()
        } else {
            render_typed_grid_cell(cell, cx)
        };
        let rendered_cell = if is_dirty || is_selected {
            div()
                .w_full()
                .h_full()
                .flex()
                .items_center()
                .gap_1()
                .px_1()
                .when(is_selected, |cell| {
                    cell.border_1()
                        .border_color(cx.theme().accent)
                        .bg(cx.theme().accent.alpha(0.12))
                })
                .when(is_dirty, |cell| {
                    cell.child(
                        div()
                            .w(px(5.))
                            .h(px(5.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(cx.theme().accent),
                    )
                })
                .child(div().flex_1().min_w(px(0.)).child(rendered))
                .when(self.deleted_rows.contains(&actual_row), |cell| cell.line_through())
                .into_any_element()
        } else {
            div()
                .w_full()
                .h_full()
                .when(self.deleted_rows.contains(&actual_row), |cell| cell.line_through())
                .child(rendered)
                .into_any_element()
        };
        div().w_full().h_full().child(rendered_cell).into_any_element()
    }

    fn cell_label(&self, row_index: usize, column_index: usize, _: &App) -> Option<gpui_kit::SharedString> {
        if row_index >= self.visible_rows_count() {
            return self
                .inserted_rows
                .get(row_index - self.visible_rows_count())?
                .get(column_index.checked_sub(1)?)
                .map(cell_text)
                .map(Into::into);
        }
        let actual_row = self.actual_row_index(row_index)?;
        let column_index = column_index.checked_sub(1)?;
        self.result
            .rows
            .get(actual_row)
            .and_then(|row| row.get(column_index))
            .map(cell_text)
            .map(Into::into)
    }
}

fn cell_text(cell: &UiCell) -> String {
    match cell {
        UiCell::Null => "NULL".to_owned(),
        UiCell::Boolean(value) => value.to_string(),
        UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => value.clone(),
    }
}
