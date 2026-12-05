//! Cell classification, JSON formatting/tree flattening, and hex/base64 byte codecs.

use std::collections::HashMap;

use db_pro_protocol::UiCell;

use super::ValueInspectorKind;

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

pub(super) fn sanitize_column_name(raw: &str) -> String {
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
