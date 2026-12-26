//! Local-only query-result snapshots: import, storage and key validation.
//!
//! Snapshots are captured from a CSV export of a query result (the app
//! already writes these from the Query Editor's Export action — see
//! `query_workbench::export_*`), never from a live re-run. Nothing here
//! talks to a database or the network: every path is a file under the
//! local snapshot directory.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use db_pro_core::application::delimited_transfer::{DelimitedFileSource, DelimitedFormat};

const SNAPSHOT_EXT: &str = "json";
/// Cell text that imports as a real NULL rather than an empty string, matching
/// the convention the app's own CSV export already writes for NULL (see
/// `query_workbench::export_rows`). Comparing "" against NULL must never
/// silently agree — that distinction is the whole point of this screen.
const NULL_TOKEN: &str = "NULL";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct SnapshotRecord {
    pub(super) name: String,
    pub(super) created_at: String,
    pub(super) source_label: String,
    pub(super) key_columns: Vec<String>,
    pub(super) columns: Vec<String>,
    pub(super) rows: Vec<Vec<Option<String>>>,
    pub(super) row_limit: usize,
    pub(super) truncated: bool,
}

/// A key issue found in [`validate_key`]: which key value, and which row
/// indexes (into `rows`) it appears on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum KeyIssue {
    Duplicate { key: String, row_indexes: Vec<usize> },
    Null { row_index: usize },
}

impl SnapshotRecord {
    pub(super) fn key_indexes(&self) -> Vec<usize> {
        self.key_columns
            .iter()
            .filter_map(|name| self.columns.iter().position(|c| c == name))
            .collect()
    }

    pub(super) fn key_value(&self, row: &[Option<String>], key_indexes: &[usize]) -> Option<String> {
        let mut parts = Vec::with_capacity(key_indexes.len());
        for &index in key_indexes {
            parts.push(row.get(index)?.clone()?);
        }
        Some(parts.join("\u{1f}"))
    }

    /// Duplicate or NULL key values block keyed comparison (and a "complete"
    /// save): FerroDB never silently picks a duplicate or coerces a NULL key
    /// into matching, because that would let two different rows masquerade as
    /// one (see Stitch screen 47, "Resolve Snapshot Capture Issues").
    pub(super) fn validate_key(&self) -> Vec<KeyIssue> {
        let key_indexes = self.key_indexes();
        if key_indexes.len() != self.key_columns.len() {
            return Vec::new();
        }
        let mut issues = Vec::new();
        let mut seen: HashMap<String, Vec<usize>> = HashMap::new();
        for (row_index, row) in self.rows.iter().enumerate() {
            match self.key_value(row, &key_indexes) {
                Some(key) => seen.entry(key).or_default().push(row_index),
                None => issues.push(KeyIssue::Null { row_index }),
            }
        }
        for (key, row_indexes) in seen {
            if row_indexes.len() > 1 {
                issues.push(KeyIssue::Duplicate { key, row_indexes });
            }
        }
        issues
    }

    pub(super) fn is_key_valid(&self) -> bool {
        !self.key_columns.is_empty()
            && self.key_indexes().len() == self.key_columns.len()
            && self.validate_key().is_empty()
    }
}

#[derive(Debug, Clone)]
pub(super) struct SnapshotMeta {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) created_at: String,
    pub(super) source_label: String,
    pub(super) key_columns: Vec<String>,
    pub(super) row_count: usize,
    pub(super) truncated: bool,
    pub(super) key_valid: bool,
}

impl From<(&PathBuf, &SnapshotRecord)> for SnapshotMeta {
    fn from((path, record): (&PathBuf, &SnapshotRecord)) -> Self {
        Self {
            path: path.clone(),
            name: record.name.clone(),
            created_at: record.created_at.clone(),
            source_label: record.source_label.clone(),
            key_columns: record.key_columns.clone(),
            row_count: record.rows.len(),
            truncated: record.truncated,
            key_valid: record.is_key_valid(),
        }
    }
}

pub(super) fn snapshots_dir() -> PathBuf {
    db_pro_runtime::resolve_data_dir().join("snapshots")
}

fn slug(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "snapshot".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Lists every saved snapshot, newest first. A file that fails to parse is
/// skipped with its error rather than failing the whole list — one bad file
/// should never hide every other snapshot.
pub(super) fn list_snapshots() -> Result<Vec<SnapshotMeta>, String> {
    list_snapshots_in(&snapshots_dir())
}

pub(super) fn list_snapshots_in(dir: &Path) -> Result<Vec<SnapshotMeta>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let entries = std::fs::read_dir(dir).map_err(|error| format!("read {}: {error}", dir.display()))?;
    let mut metas = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("read {}: {error}", dir.display()))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some(SNAPSHOT_EXT) {
            continue;
        }
        if let Ok(record) = load_snapshot(&path) {
            metas.push(SnapshotMeta::from((&path, &record)));
        }
    }
    metas.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(metas)
}

pub(super) fn load_snapshot(path: &Path) -> Result<SnapshotRecord, String> {
    let json = std::fs::read_to_string(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    serde_json::from_str(&json).map_err(|error| format!("parse {}: {error}", path.display()))
}

/// Writes beside the target and renames, so a crash cannot leave half a file
/// (same pattern as `saved_tasks::storage::save`).
pub(super) fn save_snapshot(record: &SnapshotRecord) -> Result<PathBuf, String> {
    save_snapshot_in(&snapshots_dir(), record)
}

pub(super) fn save_snapshot_in(dir: &Path, record: &SnapshotRecord) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("create {}: {error}", dir.display()))?;
    let stamp = record.created_at.replace([':', '.'], "-");
    let path = dir.join(format!("{}-{}.{SNAPSHOT_EXT}", slug(&record.name), stamp));
    let json = serde_json::to_string_pretty(record).map_err(|error| format!("serialize snapshot: {error}"))?;
    let partial = path.with_extension(format!("{SNAPSHOT_EXT}.tmp"));
    std::fs::write(&partial, json)
        .and_then(|()| std::fs::rename(&partial, &path))
        .map_err(|error| format!("write {}: {error}", path.display()))?;
    Ok(path)
}

pub(super) fn delete_snapshot(path: &Path) -> Result<(), String> {
    std::fs::remove_file(path).map_err(|error| format!("delete {}: {error}", path.display()))
}

/// A cell equal (case-insensitively, after trimming) to the NULL token
/// imports as `None`; anything else — including an actually empty cell —
/// imports as `Some`, so empty string and NULL stay distinct all the way
/// through capture, preflight and diff.
fn import_cell(raw: &str) -> Option<String> {
    if raw.trim().eq_ignore_ascii_case(NULL_TOKEN) {
        None
    } else {
        Some(raw.to_owned())
    }
}

pub(super) struct ImportedCsv {
    pub(super) columns: Vec<String>,
    pub(super) rows: Vec<Vec<Option<String>>>,
    pub(super) truncated: bool,
}

/// Reads a CSV export (the app's own, or any export that spells NULL as the
/// literal text `NULL`) up to `row_limit` rows.
pub(super) fn import_csv(path: &Path, row_limit: usize) -> Result<ImportedCsv, String> {
    let mut source = DelimitedFileSource::open(path, DelimitedFormat::Csv, true)
        .map_err(|error| format!("open {}: {error}", path.display()))?;
    let columns = source.headers().to_vec();
    if columns.is_empty() {
        return Err(format!("{} has no header row.", path.display()));
    }
    let preview = source
        .preview_rows(row_limit.saturating_add(1))
        .map_err(|error| format!("read {}: {error}", path.display()))?;
    let truncated = preview.len() > row_limit;
    let rows = preview
        .into_iter()
        .take(row_limit)
        .map(|row| row.cells.iter().map(|cell| import_cell(cell)).collect())
        .collect();
    Ok(ImportedCsv {
        columns,
        rows,
        truncated,
    })
}

#[cfg(test)]
#[path = "tests/model_tests.rs"]
mod tests;
