//! Single-row Record Inspector drawer (`Field | Type | Value`).

use crate::app::tokens;
use std::rc::Rc;

use db_pro_protocol::{UiCell, UiColumn};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, px, AnyElement, App, ClipboardItem, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, Window,
};

use super::codecs::cell_raw_text;
use super::{RecordInspectorCallback, RecordInspectorEvent, RecordInspectorInput};

pub(crate) fn render_record_inspector_drawer(
    input: RecordInspectorInput<'_>,
    on_event: impl Fn(RecordInspectorEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let on_event: RecordInspectorCallback = Rc::new(on_event);
    let on_close = Rc::clone(&on_event);
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_size(tokens::text_ui())
                .font_semibold()
                .child(format!("Record · row {}", input.row_index + 1)),
        )
        .child(
            Button::new("record-inspector-close")
                .ghost()
                .xsmall()
                .label("Close")
                .on_click(move |_, window, cx| on_close(RecordInspectorEvent::Close, window, cx)),
        );

    let column_header = div()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_1()
        .bg(cx.theme().table_head)
        .border_b_1()
        .border_color(cx.theme().table_row_border)
        .text_size(tokens::text_badge())
        .text_color(cx.theme().table_head_foreground)
        .child(div().w(px(140.)).child("Field"))
        .child(div().w(px(90.)).child("Type"))
        .child(div().flex_1().child("Value"));

    let rows = (0..input.columns.len()).map(|col_idx| {
        let field = RecordFieldRow {
            col_idx,
            column: &input.columns[col_idx],
            cell: input.row.get(col_idx).unwrap_or(&UiCell::Null),
        };
        render_record_field_row(field, Rc::clone(&on_event), cx)
    });

    div()
        .w(px(420.))
        .h_full()
        .flex()
        .flex_col()
        .bg(cx.theme().table)
        .border_l_1()
        .border_color(cx.theme().border)
        .child(header)
        .child(column_header)
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scrollbar()
                .flex()
                .flex_col()
                .children(rows),
        )
        .into_any_element()
}

struct RecordFieldRow<'a> {
    col_idx: usize,
    column: &'a UiColumn,
    cell: &'a UiCell,
}

fn render_record_field_row(field: RecordFieldRow<'_>, on_event: RecordInspectorCallback, cx: &App) -> AnyElement {
    let col_idx = field.col_idx;
    let column = field.column;
    let cell = field.cell;
    let raw = cell_raw_text(cell);
    let is_null = matches!(cell, UiCell::Null);
    let preview = if is_null {
        "NULL".to_owned()
    } else if raw.is_empty() {
        "(empty)".to_owned()
    } else {
        truncate_chars(&raw, 72)
    };
    let on_copy_field = Rc::clone(&on_event);
    let on_copy_val = Rc::clone(&on_event);
    let on_inspect = on_event;
    let field_name = column.name.clone();
    let val_to_copy = raw;

    div()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().table_row_border)
        .child(
            div()
                .w(px(140.))
                .truncate()
                .text_size(tokens::text_caption())
                .font_semibold()
                .cursor_pointer()
                .on_mouse_down(gpui_kit::MouseButton::Left, move |_, window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(field_name.clone()));
                    on_copy_field(RecordInspectorEvent::CopyField(col_idx), window, cx);
                })
                .child(column.name.clone()),
        )
        .child(
            div()
                .w(px(90.))
                .truncate()
                .child(Tag::secondary().xsmall().child(if column.data_type.is_empty() {
                    "—".to_owned()
                } else {
                    column.data_type.clone()
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(if is_null {
                    cx.theme().muted_foreground
                } else {
                    cx.theme().foreground
                })
                .cursor_pointer()
                .on_mouse_down(gpui_kit::MouseButton::Left, move |_, window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(val_to_copy.clone()));
                    on_copy_val(RecordInspectorEvent::CopyValue(col_idx), window, cx);
                })
                .child(preview),
        )
        .child(
            Button::new(("record-inspect", col_idx))
                .ghost()
                .xsmall()
                .label("Inspect")
                .on_click(move |_, window, cx| on_inspect(RecordInspectorEvent::Inspect(col_idx), window, cx)),
        )
        .into_any_element()
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_owned();
    }
    let prefix: String = value.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}
