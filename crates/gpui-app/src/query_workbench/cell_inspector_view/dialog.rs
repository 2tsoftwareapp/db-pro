//! Value Inspector modal dialog rendering (`Raw`, `Pretty JSON`, `JSON Tree`, `Hex`, `Base64`).

use crate::app::tokens;
use std::rc::Rc;

use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::Textarea,
    label::Label,
    scroll::ScrollableElement as _,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, px, AnyElement, App, ClipboardItem, InteractiveElement as _, IntoElement as _, KeyDownEvent, MouseButton,
    ParentElement as _, Styled as _, Window,
};

use super::codecs::{bytes_metadata, json_tree_lines, sanitize_column_name};
use super::{ValueInspectorCallback, ValueInspectorEvent, ValueInspectorKind, ValueInspectorMode, ValueInspectorState};

pub(crate) fn render_value_inspector_dialog(
    state: &ValueInspectorState,
    on_event: impl Fn(ValueInspectorEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let on_event: ValueInspectorCallback = Rc::new(on_event);
    let header = render_inspector_header(state, Rc::clone(&on_event), cx);
    let mode_bar = render_mode_tabs(state, Rc::clone(&on_event), cx);
    let body = render_inspector_body(state, cx);
    let footer = render_inspector_footer(state, Rc::clone(&on_event), cx);
    let on_backdrop_close = Rc::clone(&on_event);
    let on_escape_close = on_event;

    let card = div()
        .w(px(640.))
        .max_w(px(760.))
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius_lg)
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(header)
        .child(mode_bar)
        .child(body)
        .child(footer);

    let mut backdrop = div()
        .id("value-inspector-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui_kit::hsla(0., 0., 0., 0.45))
        .p_6()
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            on_backdrop_close(ValueInspectorEvent::Close, window, cx);
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                on_escape_close(ValueInspectorEvent::Close, window, cx);
            }
        });
    if let Some(handle) = &state.focus_handle {
        backdrop = backdrop.track_focus(handle);
    }
    backdrop.child(card).into_any_element()
}

fn render_inspector_header(state: &ValueInspectorState, on_event: ValueInspectorCallback, _cx: &App) -> AnyElement {
    div()
        .flex()
        .items_start()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_size(tokens::text_body()).font_semibold().child(format!(
                    "Value inspector · {} (row {})",
                    state.column_name,
                    state.row_index + 1
                )))
                .child(render_inspector_badges(state)),
        )
        .child(
            Button::new("value-inspector-close-top")
                .ghost()
                .xsmall()
                .label("Close")
                .on_click(move |_, window, cx| on_event(ValueInspectorEvent::Close, window, cx)),
        )
        .into_any_element()
}

fn render_inspector_badges(state: &ValueInspectorState) -> AnyElement {
    let mut badges = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .child(Tag::secondary().xsmall().child(if state.data_type.is_empty() {
            "unknown".to_owned()
        } else {
            state.data_type.clone()
        }));
    if state.is_null {
        badges = badges.child(Tag::info().outline().xsmall().child("NULL"));
    }
    if state.truncated {
        badges = badges.child(Tag::warning().outline().xsmall().child("Truncated"));
    }
    if state.kind == ValueInspectorKind::Bytes && !state.truncated && !state.is_null {
        badges = badges.child(
            Tag::secondary()
                .outline()
                .xsmall()
                .child(bytes_metadata(&state.raw_text)),
        );
    }
    badges.into_any_element()
}

fn render_mode_tabs(state: &ValueInspectorState, on_event: ValueInspectorCallback, _cx: &App) -> AnyElement {
    let selected = ValueInspectorMode::ALL
        .iter()
        .position(|m| *m == state.mode)
        .unwrap_or(0);
    TabBar::new("value-inspector-mode-tabs")
        .segmented()
        .xsmall()
        .selected_index(selected)
        .children(
            ValueInspectorMode::ALL
                .into_iter()
                .map(|mode| Tab::new().label(mode.label())),
        )
        .on_click(move |index: &usize, window, cx| {
            if let Some(mode) = ValueInspectorMode::ALL.get(*index).copied() {
                on_event(ValueInspectorEvent::SetMode(mode), window, cx);
            }
        })
        .into_any_element()
}

fn render_inspector_body(state: &ValueInspectorState, cx: &App) -> AnyElement {
    if state.is_null {
        return div()
            .h(px(220.))
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .text_color(cx.theme().muted_foreground)
            .child(Label::new("NULL").text_color(cx.theme().muted_foreground))
            .into_any_element();
    }
    if state.mode == ValueInspectorMode::JsonTree {
        return render_json_tree_body(&state.raw_text, cx);
    }
    if let Some(editor) = &state.preview_editor {
        return div()
            .h(px(260.))
            .child(Textarea::new(editor).h(px(260.)).readonly(true))
            .into_any_element();
    }
    let text = state.displayed_text();
    div()
        .h(px(260.))
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .bg(cx.theme().background)
        .p_2()
        .overflow_y_scrollbar()
        .text_size(tokens::text_ui())
        .font_family(cx.theme().mono_font_family.clone())
        .child(text)
        .into_any_element()
}

fn render_json_tree_body(raw_text: &str, cx: &App) -> AnyElement {
    let lines = json_tree_lines(raw_text, 400);
    div()
        .h(px(260.))
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .bg(cx.theme().background)
        .p_2()
        .overflow_y_scrollbar()
        .flex()
        .flex_col()
        .gap_1()
        .children(lines.into_iter().map(|line| {
            div()
                .text_size(tokens::text_caption())
                .font_family(cx.theme().mono_font_family.clone())
                .text_color(cx.theme().foreground)
                .child(line)
        }))
        .into_any_element()
}

fn render_inspector_footer(state: &ValueInspectorState, on_event: ValueInspectorCallback, cx: &App) -> AnyElement {
    let copy_text = state.displayed_text();
    let on_copy = Rc::clone(&on_event);
    let mut left = div().flex().items_center().gap_2().child(
        Button::new("value-inspector-copy")
            .secondary()
            .xsmall()
            .label("Copy to clipboard")
            .on_click(move |_, window, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                on_copy(ValueInspectorEvent::Copied, window, cx);
            }),
    );

    if let Ok(bytes) = state.decoded_bytes() {
        let on_export = Rc::clone(&on_event);
        let default_name = format!("{}.bin", sanitize_column_name(&state.column_name));
        left = left.child(
            Button::new("value-inspector-export-bytes")
                .secondary()
                .xsmall()
                .label("Export bytes…")
                .on_click(move |_, window, cx| {
                    on_export(
                        ValueInspectorEvent::ExportBytes(bytes.clone(), default_name.clone()),
                        window,
                        cx,
                    );
                }),
        );
    }

    let on_close = on_event;
    div()
        .flex()
        .items_center()
        .justify_between()
        .pt_1()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(left)
        .child(
            Button::new("value-inspector-close-footer")
                .primary()
                .xsmall()
                .label("Done")
                .on_click(move |_, window, cx| on_close(ValueInspectorEvent::Close, window, cx)),
        )
        .into_any_element()
}
