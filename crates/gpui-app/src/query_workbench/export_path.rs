//! Where an export goes: default names, typed paths and matching extensions.

use std::path::{Path, PathBuf};

/// Endings that follow the chosen format; anything else in a name was typed on purpose.
const KNOWN_EXTENSIONS: [&str; 6] = ["csv", "tsv", "json", "xlsx", "md", "sql"];
const MAX_STEM_CHARS: usize = 80;

pub(super) fn home_folder() -> Option<PathBuf> {
    std::env::home_dir().filter(|home| home.is_absolute())
}

/// The downloads folder when there is one, else the home folder.
pub(super) fn default_folder() -> Option<PathBuf> {
    let home = home_folder()?;
    let downloads = home.join("Downloads");
    Some(if downloads.is_dir() { downloads } else { home })
}

/// A name in `folder` that no file has yet: `orders.csv`, `orders-2.csv`, …
pub(super) fn unused_path(folder: &Path, stem: &str, extension: &str) -> PathBuf {
    let first = folder.join(format!("{stem}.{extension}"));
    if !first.exists() {
        return first;
    }
    (2..1000)
        .map(|number| folder.join(format!("{stem}-{number}.{extension}")))
        .find(|path| !path.exists())
        .unwrap_or(first)
}

/// Reads a typed destination; `~/` stands for `home`.
pub(super) fn typed_path(text: &str, home: Option<&Path>) -> Result<PathBuf, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Choose where to save the file.");
    }
    let path = match (text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(text),
    };
    if path.is_absolute() {
        Ok(path)
    } else {
        Err("Enter the full path, or use Browse.")
    }
}

/// Swaps the ending for the new format, unless the user chose one of their own.
pub(super) fn with_format_extension(text: &str, extension: &str) -> Option<String> {
    let (stem, current) = text.trim_end().rsplit_once('.')?;
    let known = KNOWN_EXTENSIONS.iter().any(|known| current.eq_ignore_ascii_case(known));
    (known && !current.eq_ignore_ascii_case(extension)).then(|| format!("{stem}.{extension}"))
}

/// A file name made of a tab or table name.
pub(super) fn file_stem(name: &str) -> String {
    let name = name.trim();
    let name = name.strip_suffix(".sql").unwrap_or(name);
    let cleaned: String = name
        .chars()
        .take(MAX_STEM_CHARS)
        .map(|character| {
            if character.is_alphanumeric() || character == '_' || character == '-' {
                character
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.trim_matches('_').is_empty() {
        "result".to_owned()
    } else {
        cleaned
    }
}

#[cfg(test)]
#[path = "tests/export_path_tests.rs"]
mod tests;
