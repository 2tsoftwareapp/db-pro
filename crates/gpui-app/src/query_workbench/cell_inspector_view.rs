//! Cell Value Inspector dialog (`Raw`, `Pretty JSON`, `JSON Tree`, `Hex`, `Base64`)
//! and single-row Record Inspector drawer (`Field | Type | Value`).

use std::collections::HashMap;
use std::rc::Rc;

use db_pro_protocol::{UiCell, UiColumn};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    input::{Textarea, TextareaState},
    label::Label,
    scroll::ScrollableElement as _,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, px, AnyElement, App, AppContext as _, ClipboardItem, Entity, FocusHandle, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, MouseButton, ParentElement as _, Styled as _, Window,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ValueInspectorMode {
    #[default]
    Raw,
    PrettyJson,
    JsonTree,
    Hex,
    Base64,
}

impl ValueInspectorMode {
    pub(crate) const ALL: [Self; 5] = [Self::Raw, Self::PrettyJson, Self::JsonTree, Self::Hex, Self::Base64];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Raw => "Raw",
            Self::PrettyJson => "Pretty JSON",
            Self::JsonTree => "JSON Tree",
            Self::Hex => "Hex",
            Self::Base64 => "Base64",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ValueInspectorKind {
    Text,
    Json,
    Bytes,
    Scalar,
}

#[derive(Debug, Clone)]
pub(crate) enum ValueInspectorEvent {
    SetMode(ValueInspectorMode),
    Copied,
    ExportBytes(Vec<u8>, String),
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RecordInspectorEvent {
    Close,
    Inspect(usize),
    CopyField(usize),
    CopyValue(usize),
}

pub(crate) struct RecordInspectorInput<'a> {
    pub(crate) row_index: usize,
    pub(crate) columns: &'a [UiColumn],
    pub(crate) row: &'a [UiCell],
}

type ValueInspectorCallback = Rc<dyn Fn(ValueInspectorEvent, &mut Window, &mut App)>;
type RecordInspectorCallback = Rc<dyn Fn(RecordInspectorEvent, &mut Window, &mut App)>;

pub(crate) struct ValueInspectorState {
    pub(crate) row_index: usize,
    #[allow(dead_code)] // Preserved for diagnostics/inspectors that track cell coordinates.
    pub(crate) column_index: usize,
    pub(crate) column_name: String,
    pub(crate) data_type: String,
    #[allow(dead_code)] // Preserved for raw cell inspection callers.
    pub(crate) cell: UiCell,
    pub(crate) kind: ValueInspectorKind,
    pub(crate) mode: ValueInspectorMode,
    pub(crate) truncated: bool,
    pub(crate) raw_text: String,
    pub(crate) is_null: bool,
    pub(crate) preview_editor: Option<Entity<TextareaState>>,
    synced_mode: Option<ValueInspectorMode>,
    focus_handle: Option<FocusHandle>,
}

impl ValueInspectorState {
    pub(crate) fn open(
        row_index: usize,
        column_index: usize,
        column: &UiColumn,
        cell: UiCell,
        truncated: bool,
    ) -> Self {
        let kind = classify_cell(&cell, &column.data_type);
        let default_mode = match kind {
            ValueInspectorKind::Json => ValueInspectorMode::PrettyJson,
            ValueInspectorKind::Bytes => ValueInspectorMode::Hex,
            ValueInspectorKind::Text | ValueInspectorKind::Scalar => ValueInspectorMode::Raw,
        };
        let is_null = matches!(cell, UiCell::Null);
        let raw_text = cell_raw_text(&cell);
        Self {
            row_index,
            column_index,
            column_name: column.name.clone(),
            data_type: column.data_type.clone(),
            cell,
            kind,
            mode: default_mode,
            truncated,
            raw_text,
            is_null,
            preview_editor: None,
            synced_mode: None,
            focus_handle: None,
        }
    }

    pub(crate) fn set_mode(&mut self, mode: ValueInspectorMode, window: &mut Window, cx: &mut App) {
        self.mode = mode;
        self.ensure_editor(window, cx);
    }

    pub(crate) fn ensure_editor(&mut self, window: &mut Window, cx: &mut App) {
        if self.focus_handle.is_none() {
            let handle = cx.focus_handle();
            handle.focus(window, cx);
            self.focus_handle = Some(handle);
        }
        if self.mode == ValueInspectorMode::JsonTree {
            return;
        }
        if self.preview_editor.is_some() && self.synced_mode == Some(self.mode) {
            return;
        }
        let content = self.displayed_text();
        let editor = match &self.preview_editor {
            Some(existing) => {
                existing.update(cx, |state, cx| {
                    state.set_value(&content, window, cx);
                });
                existing.clone()
            }
            None => cx.new(|cx| {
                let mut state = TextareaState::new(window, cx);
                state.set_value(&content, window, cx);
                state
            }),
        };
        self.preview_editor = Some(editor);
        self.synced_mode = Some(self.mode);
    }

    pub(crate) fn displayed_text(&self) -> String {
        if self.is_null {
            return "NULL".to_owned();
        }
        match self.mode {
            ValueInspectorMode::Raw => self.raw_text.clone(),
            ValueInspectorMode::PrettyJson => pretty_json(&self.raw_text).unwrap_or_else(|| self.raw_text.clone()),
            ValueInspectorMode::JsonTree => json_tree_lines(&self.raw_text, 400).join("\n"),
            ValueInspectorMode::Hex => self.formatted_bytes(true),
            ValueInspectorMode::Base64 => self.formatted_bytes(false),
        }
    }

    fn formatted_bytes(&self, hex: bool) -> String {
        if self.truncated {
            return "(Value truncated for display — byte decoding disabled)".to_owned();
        }
        let decoded = if self.kind == ValueInspectorKind::Bytes {
            decode_bytes_payload(&self.raw_text)
        } else {
            Ok(self.raw_text.as_bytes().to_vec())
        };
        match decoded {
            Ok(bytes) if hex => encode_hex(&bytes),
            Ok(bytes) => encode_base64(&bytes),
            Err(error) => format!("({} unavailable: {error})", if hex { "hex" } else { "base64" }),
        }
    }

    pub(crate) fn decoded_bytes(&self) -> Result<Vec<u8>, String> {
        if self.is_null {
            return Err("Cell is NULL".to_owned());
        }
        if self.truncated {
            return Err("Value is truncated for display".to_owned());
        }
        if self.kind != ValueInspectorKind::Bytes {
            return Err("Cell is not binary bytes".to_owned());
        }
        decode_bytes_payload(&self.raw_text)
    }
}

pub(crate) fn classify_cell(cell: &UiCell, data_type: &str) -> ValueInspectorKind {
    let normalized = data_type.to_ascii_lowercase();
    if matches!(cell, UiCell::Json(_)) || normalized.contains("json") {
        return ValueInspectorKind::Json;
    }
    if matches!(cell, UiCell::Bytes(_))
        || normalized.contains("bytea")
        || normalized.contains("blob")
        || normalized.contains("binary")
    {
        return ValueInspectorKind::Bytes;
    }
    if matches!(cell, UiCell::Text(value) if value.chars().count() > 120) {
        return ValueInspectorKind::Text;
    }
    ValueInspectorKind::Scalar
}

pub(crate) fn cell_raw_text(cell: &UiCell) -> String {
    match cell {
        UiCell::Null => "NULL".to_owned(),
        UiCell::Boolean(v) => v.to_string(),
        UiCell::Number(v) | UiCell::Text(v) | UiCell::Json(v) | UiCell::Bytes(v) => v.clone(),
    }
}

pub(crate) fn pretty_json(raw: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(raw).ok()?;
    serde_json::to_string_pretty(&value).ok()
}

pub(crate) fn json_tree_lines(raw: &str, max_lines: usize) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return vec!["(not valid JSON)".into()];
    };
    let mut lines = Vec::new();
    walk_json(&value, String::new(), &mut lines, max_lines);
    if lines.is_empty() {
        lines.push("(empty)".into());
    }
    lines
}

fn walk_json(value: &serde_json::Value, path: String, out: &mut Vec<String>, max_lines: usize) {
    if out.len() >= max_lines {
        return;
    }
    match value {
        serde_json::Value::Object(map) => {
            if map.is_empty() {
                out.push(format!("{path} = {{}}"));
                return;
            }
            for (key, child) in map {
                let next = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                walk_json(child, next, out, max_lines);
            }
        }
        serde_json::Value::Array(items) => {
            if items.is_empty() {
                out.push(format!("{path} = []"));
                return;
            }
            for (idx, child) in items.iter().enumerate() {
                walk_json(child, format!("{path}[{idx}]"), out, max_lines);
            }
        }
        other => {
            out.push(format!("{path} = {other}"));
        }
    }
}

pub(crate) fn decode_bytes_payload(raw: &str) -> Result<Vec<u8>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(hex) = trimmed.strip_prefix("\\x").or_else(|| trimmed.strip_prefix("0x")) {
        return decode_hex_digits(hex);
    }
    if let Ok(bytes) = base64_decode(trimmed) {
        return Ok(bytes);
    }
    Ok(trimmed.as_bytes().to_vec())
}

fn decode_hex_digits(hex: &str) -> Result<Vec<u8>, String> {
    let hex = hex.trim();
    if !hex.len().is_multiple_of(2) {
        return Err("hex length must be even".into());
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    let bytes = hex.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = hex_nibble(bytes[i])?;
        let lo = hex_nibble(bytes[i + 1])?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(format!("invalid hex digit {}", b as char)),
    }
}

fn base64_decode(input: &str) -> Result<Vec<u8>, ()> {
    let alphabet: HashMap<u8, u8> = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
        .iter()
        .enumerate()
        .map(|(i, b)| (*b, i as u8))
        .collect();
    let cleaned: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if cleaned.is_empty()
        || !cleaned.len().is_multiple_of(4)
        || !cleaned.iter().all(|b| *b == b'=' || alphabet.contains_key(b))
    {
        return Err(());
    }
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in cleaned {
        if byte == b'=' {
            break;
        }
        let val = *alphabet.get(&byte).ok_or(())? as u32;
        buffer = (buffer << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::from("\\x");
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub(crate) fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub(crate) fn bytes_metadata(raw: &str) -> String {
    match decode_bytes_payload(raw) {
        Ok(bytes) => format!("{} byte(s)", bytes.len()),
        Err(err) => format!("unreadable ({err})"),
    }
}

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
                .child(div().text_size(px(14.)).font_semibold().child(format!(
                    "Value inspector · {} (row {})",
                    state.column_name,
                    state.row_index + 1
                )))
                .child(badges),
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
        .text_size(px(13.))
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
                .text_size(px(12.))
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

pub(crate) fn export_inspector_bytes_dialog(bytes: Vec<u8>, default_name: String) {
    let task = async move {
        let dialog = rfd::AsyncFileDialog::new()
            .set_title("Export cell bytes")
            .set_file_name(&default_name);
        if let Some(file) = dialog.save_file().await {
            let _ = file.write(&bytes).await;
        }
    };
    drop(std::thread::spawn(move || {
        let _ = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|rt| rt.block_on(task));
    }));
}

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
                .text_size(px(13.))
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
        .text_size(px(11.))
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
                .text_size(px(12.))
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
                .text_size(px(12.))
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

fn sanitize_column_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.trim_matches('_').is_empty() {
        "cell".to_owned()
    } else {
        cleaned
    }
}

#[cfg(test)]
#[path = "tests/cell_inspector_view_tests.rs"]
mod tests;
