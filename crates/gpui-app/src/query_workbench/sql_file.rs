use std::path::{Path, PathBuf};

pub(super) const MAX_SQL_FILE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SqlFileBinding {
    pub(super) path: Option<PathBuf>,
}

impl SqlFileBinding {
    pub(super) fn bind(&mut self, path: PathBuf) -> String {
        let title = sql_file_title(&path);
        self.path = Some(path);
        title
    }

    pub(super) fn restore(path: Option<&str>) -> Self {
        Self {
            path: path.map(PathBuf::from),
        }
    }

    pub(super) fn saved_path(&self) -> Option<String> {
        self.path.as_ref().map(|path| path.to_string_lossy().into_owned())
    }
}

pub(super) fn sql_file_title(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("SQL file")
        .to_owned()
}

pub(super) fn is_sql_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sql"))
}

pub(super) fn decode_sql_file(bytes: Vec<u8>) -> Result<String, String> {
    if bytes.len() > MAX_SQL_FILE_BYTES {
        return Err("The SQL file is larger than 64 MiB.".to_owned());
    }
    String::from_utf8(bytes).map_err(|_| "The SQL file is not valid UTF-8.".to_owned())
}

#[cfg(test)]
#[path = "tests/sql_file_tests.rs"]
mod tests;
