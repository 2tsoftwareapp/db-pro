//! How one grid cell looks, and the editor that opens inside it.

use db_pro_protocol::{UiCell, UiQueryResult, UiTableInfo};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    date_picker::{DatePicker, DatePickerState},
    input::{Input, InputState, Textarea, TextareaState},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    tag::Tag,
    ActiveTheme as _, Icon, Sizable as _,
};
use gpui_kit::{
    actions, div, AnyElement, App, Entity, Hsla, InteractiveElement as _, IntoElement as _, KeyBinding, KeyDownEvent,
    ParentElement as _, Styled as _, WeakEntity,
};

use super::results_view::{is_numeric_column, is_temporal_column, render_typed_grid_cell};
use super::table_data_edit::review::StagedRef;
use super::table_data_edit::values::{now_iso_timestamp, now_zoned_timestamp, today_iso_date, CellEditorHint};
use super::table_data_grid::CellMove;
use super::QueryWorkbench;
use crate::app::tokens;

const CELL_EDITOR_CONTEXT: &str = "TableCellEditor";

actions!(table_cell_editor, [StageAndEditNext, StageAndEditPrevious]);

/// The text box and the window both use Tab themselves, so the cell editor needs its own keys.
pub(crate) fn register_table_cell_keys(cx: &mut App) {
    const IN_EDITOR: &str = "TableCellEditor > Input";
    cx.bind_keys([
        KeyBinding::new("tab", StageAndEditNext, Some(IN_EDITOR)),
        KeyBinding::new("shift-tab", StageAndEditPrevious, Some(IN_EDITOR)),
    ]);
}

/// What the grid knows about a column besides its values.
pub(super) struct ColumnLook {
    pub(super) type_label: String,
    pub(super) is_primary_key: bool,
    pub(super) is_foreign_key: bool,
    pub(super) is_read_only: bool,
    pub(super) is_numeric: bool,
    pub(super) is_temporal: bool,
    pub(super) enum_labels: Vec<String>,
}

pub(super) fn column_looks(result: &UiQueryResult, info: Option<&UiTableInfo>) -> Vec<ColumnLook> {
    let primary_key = info.and_then(|info| info.primary_key.as_deref()).unwrap_or_default();
    result
        .columns
        .iter()
        .map(|column| {
            let details = info.and_then(|info| info.columns.iter().find(|item| item.name == column.name));
            let enum_labels = details.map_or_else(Vec::new, |details| details.enum_labels.clone());
            ColumnLook {
                type_label: if enum_labels.is_empty() {
                    column.data_type.to_ascii_lowercase()
                } else {
                    "enum".to_owned()
                },
                is_primary_key: primary_key.contains(&column.name),
                is_foreign_key: info.is_some_and(|info| {
                    info.foreign_keys
                        .iter()
                        .any(|key| key.from_columns.contains(&column.name))
                }),
                is_read_only: primary_key.is_empty()
                    || details.is_some_and(|details| details.is_generated || details.is_identity),
                is_numeric: is_numeric_column(&column.data_type),
                is_temporal: is_temporal_column(&column.data_type),
                enum_labels,
            }
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EnumTone {
    Good,
    Bad,
    Waiting,
    Moving,
    Neutral,
}

/// Colors a label by what it usually means; an unknown word stays neutral.
pub(super) fn enum_tone(label: &str) -> EnumTone {
    const BAD: &[&str] = &[
        "cancel", "fail", "error", "refund", "reject", "inactive", "unpaid", "overdue", "expired", "blocked",
        "deleted", "banned", "churn",
    ];
    const WAITING: &[&str] = &[
        "pending", "draft", "hold", "wait", "trial", "queued", "paused", "review",
    ];
    const MOVING: &[&str] = &[
        "ship", "process", "running", "progress", "transit", "sent", "open", "new",
    ];
    const GOOD: &[&str] = &[
        "paid", "active", "complete", "success", "deliver", "approved", "done", "resolved", "verified", "enabled",
    ];
    let label = label.to_ascii_lowercase();
    let mentions = |words: &[&str]| words.iter().any(|word| label.contains(word));
    if mentions(BAD) {
        EnumTone::Bad
    } else if mentions(WAITING) {
        EnumTone::Waiting
    } else if mentions(GOOD) {
        EnumTone::Good
    } else if mentions(MOVING) {
        EnumTone::Moving
    } else {
        EnumTone::Neutral
    }
}

fn enum_pill(label: &str) -> Tag {
    let tag = match enum_tone(label) {
        EnumTone::Good => Tag::success(),
        EnumTone::Bad => Tag::danger(),
        EnumTone::Waiting => Tag::warning(),
        EnumTone::Moving => Tag::info(),
        EnumTone::Neutral => Tag::secondary(),
    };
    tag.outline().small().child(label.to_owned())
}

pub(super) fn render_grid_cell(cell: &UiCell, look: &ColumnLook, cx: &App) -> AnyElement {
    match cell {
        UiCell::Text(label) if !look.enum_labels.is_empty() => div()
            .flex()
            .items_center()
            .size_full()
            .px_2()
            .child(enum_pill(label))
            .into_any_element(),
        UiCell::Text(value) if look.is_temporal => div()
            .flex()
            .items_center()
            .size_full()
            .px_2()
            .text_size(tokens::text_caption())
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().cyan)
            .truncate()
            .child(value.clone())
            .into_any_element(),
        UiCell::Number(value) if look.is_foreign_key => div()
            .flex()
            .items_center()
            .justify_end()
            .size_full()
            .px_2()
            .text_size(tokens::text_caption())
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().blue)
            .truncate()
            .child(value.clone())
            .into_any_element(),
        _ => render_typed_grid_cell(cell, cx),
    }
}

/// A value the new row leaves to the database.
pub(super) fn render_default_cell(cx: &App) -> AnyElement {
    div()
        .flex()
        .items_center()
        .size_full()
        .px_2()
        .text_size(tokens::text_caption())
        .italic()
        .text_color(cx.theme().muted_foreground)
        .child("DEFAULT")
        .into_any_element()
}

/// The editor of the open cell, as the grid needs it.
pub(super) struct InlineEditor {
    pub(super) cell: (usize, usize),
    pub(super) text: Option<Entity<InputState>>,
    pub(super) binary: Option<Entity<TextareaState>>,
    pub(super) hint: CellEditorHint,
    pub(super) date_picker: Option<Entity<DatePickerState>>,
    pub(super) invalid: bool,
}

impl InlineEditor {
    pub(super) fn render(
        &self,
        look: Option<&ColumnLook>,
        workbench: &WeakEntity<QueryWorkbench>,
        cx: &App,
    ) -> Option<AnyElement> {
        if let Some(binary) = &self.binary {
            return Some(Textarea::new(binary).size_full().into_any_element());
        }
        let editor = self.text.as_ref()?;
        let border = if self.invalid {
            cx.theme().danger
        } else {
            cx.theme().cyan
        };
        let (on_next, on_previous) = (workbench.clone(), workbench.clone());
        let workbench = workbench.clone();
        Some(
            div()
                .key_context(CELL_EDITOR_CONTEXT)
                .on_action(move |_: &StageAndEditNext, _, cx| {
                    let _ = on_next.update(cx, |this, cx| this.stage_and_edit_adjacent_cell(CellMove::Next, cx));
                })
                .on_action(move |_: &StageAndEditPrevious, _, cx| {
                    let _ =
                        on_previous.update(cx, |this, cx| this.stage_and_edit_adjacent_cell(CellMove::Previous, cx));
                })
                .flex()
                .items_center()
                .size_full()
                .border_2()
                .border_color(border)
                .bg(cx.theme().background)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(editor).appearance(false).xsmall()),
                )
                .children(self.render_choices(editor, look))
                .children(self.render_date_tools(editor))
                .on_key_down(move |event: &KeyDownEvent, _, cx| {
                    let handled = workbench
                        .update(cx, |workbench, cx| workbench.handle_inline_editor_key(event, cx))
                        .unwrap_or(false);
                    if handled {
                        cx.stop_propagation();
                    }
                })
                .into_any_element(),
        )
    }

    fn render_choices(&self, editor: &Entity<InputState>, look: Option<&ColumnLook>) -> Option<AnyElement> {
        let choices = match self.hint {
            CellEditorHint::Boolean => vec!["true".to_owned(), "false".to_owned()],
            CellEditorHint::Enum => look?.enum_labels.clone(),
            _ => return None,
        };
        let editor = editor.clone();
        Some(
            Button::new("inline-choices")
                .ghost()
                .xsmall()
                .icon(LucideIcon::ChevronDown)
                .tooltip("Choose a value")
                .dropdown_menu(move |menu: PopupMenu, _, _| {
                    choices.iter().fold(menu, |menu, choice| {
                        let (editor, value) = (editor.clone(), choice.clone());
                        menu.item(PopupMenuItem::new(choice.clone()).on_click(move |_, window, cx| {
                            editor.update(cx, |input, cx| {
                                input.set_value(value.clone(), window, cx);
                                input.focus(window, cx);
                            });
                        }))
                    })
                })
                .into_any_element(),
        )
    }

    fn render_date_tools(&self, editor: &Entity<InputState>) -> Option<AnyElement> {
        let picker = self.date_picker.as_ref()?;
        let (label, current): (_, fn() -> String) = match self.hint {
            CellEditorHint::ZonedDateTime => ("Now", now_zoned_timestamp),
            CellEditorHint::DateTime => ("Now", now_iso_timestamp),
            _ => ("Today", today_iso_date),
        };
        let editor = editor.clone();
        Some(
            div()
                .flex()
                .items_center()
                .flex_shrink_0()
                .child(
                    DatePicker::new(picker)
                        .xsmall()
                        .appearance(false)
                        .placeholder("")
                        .w(tokens::grid_date_button_width()),
                )
                .child(
                    Button::new("inline-date-now")
                        .ghost()
                        .xsmall()
                        .label(label)
                        .on_click(move |_, window, cx| {
                            editor.update(cx, |input, cx| {
                                input.set_value(current(), window, cx);
                                input.focus(window, cx);
                            });
                        }),
                )
                .into_any_element(),
        )
    }
}

/// PK and FK marks shown in headers and in the inspector.
pub(super) fn key_icon(is_primary_key: bool, is_foreign_key: bool, cx: &App) -> Option<Icon> {
    if is_primary_key {
        Some(Icon::new(LucideIcon::KeyRound).xsmall().text_color(cx.theme().warning))
    } else if is_foreign_key {
        Some(Icon::new(LucideIcon::Link).xsmall().text_color(cx.theme().blue))
    } else {
        None
    }
}

pub(super) fn staged_color(target: StagedRef, cx: &App) -> Hsla {
    match target {
        StagedRef::Cell { .. } => cx.theme().warning,
        StagedRef::Insert(_) => cx.theme().success,
        StagedRef::Delete(_) => cx.theme().danger,
    }
}

#[cfg(test)]
#[path = "tests/table_data_cells_tests.rs"]
mod tests;
