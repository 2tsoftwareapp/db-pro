//! Column masking applied to query exports before anything is rendered or saved.

use std::io::Write as _;
use std::path::Path;

use db_pro_core::domain::masking::{ColumnMask, MaskRule, mask_cell, suggest_sensitive_columns};
use db_pro_protocol::{UiCell, UiQueryResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MaskChoice {
    Off,
    Redact,
    Hash,
    Partial,
}

impl MaskChoice {
    pub(super) const ALL: [Self; 4] = [Self::Off, Self::Redact, Self::Hash, Self::Partial];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Off => "No mask",
            Self::Redact => "Redact",
            Self::Hash => "Hash",
            Self::Partial => "Partial",
        }
    }

    fn rule(self) -> Option<MaskRule> {
        match self {
            Self::Off => None,
            Self::Redact => Some(MaskRule::Redact),
            Self::Hash => Some(MaskRule::Hash),
            Self::Partial => Some(MaskRule::PartialReveal),
        }
    }
}

/// Masks the named columns (or the detected sensitive ones) and returns their names.
/// Refuses rather than export raw data when a name matches nothing.
pub(super) fn apply_mask(
    result: &mut UiQueryResult,
    columns: &str,
    choice: MaskChoice,
    key_material: &str,
) -> Result<Vec<String>, String> {
    let Some(rule) = choice.rule() else {
        return Ok(Vec::new());
    };
    let headers = result
        .columns
        .iter()
        .map(|column| column.name.clone())
        .collect::<Vec<_>>();
    let mut targets = columns
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if targets.is_empty() {
        targets = suggest_sensitive_columns(&headers);
    }
    if targets.is_empty() {
        return Err("No sensitive column was detected. Name the columns to mask.".to_owned());
    }
    if let Some(missing) = targets
        .iter()
        .find(|target| !headers.iter().any(|header| header.eq_ignore_ascii_case(target)))
    {
        return Err(format!(
            "Column `{missing}` is not in the result; nothing was exported."
        ));
    }
    let masked_indexes = headers
        .iter()
        .enumerate()
        .filter(|(_, header)| targets.iter().any(|target| header.eq_ignore_ascii_case(target)))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    for row in &mut result.rows {
        for &index in &masked_indexes {
            let Some(cell) = row.get_mut(index) else {
                continue;
            };
            let text = match cell {
                UiCell::Null => continue,
                UiCell::Boolean(value) => value.to_string(),
                UiCell::Number(value) | UiCell::Text(value) | UiCell::Json(value) | UiCell::Bytes(value) => {
                    value.clone()
                }
            };
            let column = ColumnMask {
                column: headers[index].clone(),
                rule,
                replacement: String::new(),
                keep_prefix: 2,
                keep_suffix: 2,
            };
            *cell = UiCell::Text(mask_cell(Some(&text), &column, true, key_material));
        }
    }
    Ok(targets)
}

/// The per-install key that keeps hashes stable across exports; created on first use.
pub(super) fn key_material(data_dir: &Path) -> Result<String, String> {
    let path = data_dir.join("masking.key");
    match std::fs::read_to_string(&path) {
        Ok(key) if !key.trim().is_empty() => return Ok(key.trim().to_owned()),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        // Replacing an unreadable key would silently change every hash.
        Err(error) => return Err(format!("Cannot read {}: {error}", path.display())),
    }
    std::fs::create_dir_all(data_dir).map_err(|error| format!("Cannot create {}: {error}", data_dir.display()))?;
    let key = uuid::Uuid::new_v4().to_string();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options
        .open(&path)
        .and_then(|mut file| file.write_all(key.as_bytes()))
        .map_err(|error| format!("Cannot write {}: {error}", path.display()))?;
    Ok(key)
}

#[cfg(test)]
#[path = "tests/masking_tests.rs"]
mod tests;
