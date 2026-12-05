//! Cell Value Inspector dialog (`Raw`, `Pretty JSON`, `JSON Tree`, `Hex`, `Base64`)
//! and single-row Record Inspector drawer (`Field | Type | Value`).

mod codecs;
mod dialog;
mod record_drawer;

use std::rc::Rc;

use db_pro_protocol::{UiCell, UiColumn};
use gpui_kit::component::input::TextareaState;
use gpui_kit::{App, AppContext as _, Entity, FocusHandle, Window};

#[allow(unused_imports)]
pub(crate) use self::codecs::{
    bytes_metadata, cell_raw_text, classify_cell, decode_bytes_payload, encode_base64, encode_hex,
    export_inspector_bytes_dialog, json_tree_lines, pretty_json,
};
pub(crate) use self::dialog::render_value_inspector_dialog;
pub(crate) use self::record_drawer::render_record_inspector_drawer;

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
    pub(super) focus_handle: Option<FocusHandle>,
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

#[cfg(test)]
#[path = "tests/cell_inspector_view_tests.rs"]
mod tests;
