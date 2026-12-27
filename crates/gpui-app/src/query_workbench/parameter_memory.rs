//! `query-parameters.json` in the data directory: the values last run with each saved query (#662).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use db_pro_core::domain::query::parameter_binding::ParameterDefault;

const FILE_NAME: &str = "query-parameters.json";

/// Reads the file on every call: each connection has its own editor, and a copy held by one would
/// overwrite what another saved. Remembers nothing until it has a directory.
#[derive(Default)]
pub(super) struct ParameterMemory {
    path: Option<PathBuf>,
}

type Queries = BTreeMap<String, Vec<ParameterDefault>>;

impl ParameterMemory {
    pub(super) fn new(data_dir: &Path) -> Self {
        Self {
            path: Some(data_dir.join(FILE_NAME)),
        }
    }

    pub(super) fn get(&self, query_id: &str) -> Result<Vec<ParameterDefault>, String> {
        Ok(self.read()?.remove(query_id).unwrap_or_default())
    }

    pub(super) fn remember(&self, query_id: &str, values: Vec<ParameterDefault>) -> Result<(), String> {
        if values.is_empty() {
            return Ok(());
        }
        let mut queries = self.read()?;
        if queries.get(query_id) == Some(&values) {
            return Ok(());
        }
        queries.insert(query_id.to_owned(), values);
        self.write(&queries)
    }

    pub(super) fn forget(&self, query_id: &str) -> Result<(), String> {
        let mut queries = self.read()?;
        match queries.remove(query_id) {
            Some(_) => self.write(&queries),
            None => Ok(()),
        }
    }

    /// A file that cannot be read is an error, so that nothing is written over it.
    fn read(&self) -> Result<Queries, String> {
        let Some(path) = &self.path else {
            return Ok(Queries::new());
        };
        match std::fs::read_to_string(path) {
            Ok(json) => serde_json::from_str(&json).map_err(|error| format!("parse {}: {error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Queries::new()),
            Err(error) => Err(format!("read {}: {error}", path.display())),
        }
    }

    /// Writes beside the target and renames, so a crash cannot leave half a file.
    fn write(&self, queries: &Queries) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let json =
            serde_json::to_string_pretty(queries).map_err(|error| format!("serialize query parameters: {error}"))?;
        let partial = path.with_extension("json.tmp");
        std::fs::write(&partial, json)
            .and_then(|()| std::fs::rename(&partial, path))
            .map_err(|error| format!("write {}: {error}", path.display()))
    }
}

#[cfg(test)]
#[path = "tests/parameter_memory_tests.rs"]
mod tests;
