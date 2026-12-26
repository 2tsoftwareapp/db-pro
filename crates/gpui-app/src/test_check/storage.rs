//! `test-checks.json` in the data directory — name, SQL, declared parameter types, and
//! assertion only. Never a runtime bind value or credential.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::model::TestCheck;

const FILE_NAME: &str = "test-checks.json";
const CURRENT_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct TestCheckStore {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    pub(crate) checks: Vec<TestCheck>,
}

impl TestCheckStore {
    pub(crate) fn new() -> Self {
        Self {
            version: CURRENT_VERSION,
            checks: Vec::new(),
        }
    }
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("read {}: {error}", path.display())),
    }
}

pub(crate) fn checks_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

pub(crate) fn load(data_dir: &Path) -> Result<(TestCheckStore, PathBuf), String> {
    let path = checks_file_path(data_dir);
    let Some(json) = read(&path)? else {
        return Ok((TestCheckStore::new(), path));
    };
    let store: TestCheckStore =
        serde_json::from_str(&json).map_err(|error| format!("parse {}: {error}", path.display()))?;
    if store.version > CURRENT_VERSION {
        return Err(format!("{} was written by a newer version", path.display()));
    }
    Ok((store, path))
}

/// Copies an unparseable `test-checks.json` to a sibling `.corrupt` file before anything can
/// overwrite it, so a hand-edited or otherwise unrecoverable file isn't silently lost on the
/// next save. Best-effort: a missing source file or a failed copy is not an error here, since
/// the caller is reporting the original parse failure regardless.
pub(crate) fn backup_corrupt(path: &Path) {
    let mut backup = path.as_os_str().to_os_string();
    backup.push(".corrupt");
    let _ = std::fs::copy(path, PathBuf::from(backup));
}

/// Writes beside the target and renames, so a crash cannot leave half a file.
pub(crate) fn save(path: &Path, store: &TestCheckStore) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|error| format!("create {}: {error}", parent.display()))?;
    }
    let mut store = store.clone();
    store.version = CURRENT_VERSION;
    let json = serde_json::to_string_pretty(&store).map_err(|error| format!("serialize test checks: {error}"))?;
    let partial = path.with_extension("json.tmp");
    std::fs::write(&partial, json)
        .and_then(|()| std::fs::rename(&partial, path))
        .map_err(|error| format!("write {}: {error}", path.display()))
}

#[cfg(test)]
#[path = "tests/storage_tests.rs"]
mod tests;
