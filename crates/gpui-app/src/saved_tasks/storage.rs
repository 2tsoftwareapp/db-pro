//! `saved-tasks.json` in the data directory, seeded once from the egui app's storage.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use db_pro_core::domain::saved_task::SavedTaskStore;

const FILE_NAME: &str = "saved-tasks.json";
const LEGACY_STORAGE_KEY: &str = "dbpro.native.saved-tasks-v1";

fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("read {}: {error}", path.display())),
    }
}

fn parse(json: &str, source: &Path) -> Result<SavedTaskStore, String> {
    let store: SavedTaskStore =
        serde_json::from_str(json).map_err(|error| format!("parse {}: {error}", source.display()))?;
    if store.version > SavedTaskStore::CURRENT_VERSION {
        return Err(format!("{} was written by a newer version", source.display()));
    }
    Ok(store)
}

fn legacy_store(legacy: &Path) -> Result<Option<SavedTaskStore>, String> {
    let Some(contents) = read(legacy)? else {
        return Ok(None);
    };
    let state: HashMap<String, String> =
        ron::from_str(&contents).map_err(|error| format!("parse {}: {error}", legacy.display()))?;
    state
        .get(LEGACY_STORAGE_KEY)
        .map(|json| parse(json, legacy))
        .transpose()
}

pub(super) fn load(data_dir: &Path, legacy: Option<&Path>) -> Result<(SavedTaskStore, PathBuf), String> {
    let path = data_dir.join(FILE_NAME);
    if let Some(json) = read(&path)? {
        return Ok((parse(&json, &path)?, path));
    }
    let imported = legacy.map(legacy_store).transpose()?.flatten();
    if let Some(store) = &imported {
        save(&path, store)?;
    }
    Ok((imported.unwrap_or_else(SavedTaskStore::new), path))
}

/// Writes beside the target and renames, so a crash cannot leave half a file.
pub(super) fn save(path: &Path, store: &SavedTaskStore) -> Result<(), String> {
    let json = serde_json::to_string_pretty(store).map_err(|error| format!("serialize saved tasks: {error}"))?;
    let partial = path.with_extension("json.tmp");
    std::fs::write(&partial, json)
        .and_then(|()| std::fs::rename(&partial, path))
        .map_err(|error| format!("write {}: {error}", path.display()))
}
