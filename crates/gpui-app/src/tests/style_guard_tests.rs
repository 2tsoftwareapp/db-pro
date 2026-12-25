//! Keeps colors and sizes coming from the theme and the design tokens.

use std::{fs, path::Path};

/// Hand-written `px(..)` sizes still present outside the theme and token files.
/// Only lower this number: new sizes belong in `db-pro-design-tokens`.
const PX_LITERAL_BUDGET: usize = 475;

fn sources(dir: &Path, files: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).expect("readable source directory") {
        let path = entry.expect("readable directory entry").path();
        let name = path.to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            if !name.ends_with("/tests") {
                sources(&path, files);
            }
        } else if name.ends_with(".rs") && !name.ends_with("app/theme.rs") && !name.ends_with("app/tokens.rs") {
            files.push((name, fs::read_to_string(&path).expect("readable source file")));
        }
    }
}

/// Occurrences of `call` followed by a numeric literal, not preceded by an identifier character.
fn literal_calls(text: &str, call: &str) -> usize {
    text.match_indices(call)
        .filter(|(at, _)| {
            let before = text[..*at].chars().next_back();
            let after = text[at + call.len()..].chars().next();
            !before.is_some_and(|c| c.is_alphanumeric() || c == '_') && after.is_some_and(|c| c.is_ascii_digit())
        })
        .count()
}

fn all_sources() -> Vec<(String, String)> {
    let mut files = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    files
}

#[test]
fn colors_come_from_the_theme() {
    let offenders: Vec<String> = all_sources()
        .into_iter()
        .filter(|(_, text)| {
            ["rgb(", "rgba(", "hsla("]
                .iter()
                .any(|call| literal_calls(text, call) > 0)
        })
        .map(|(name, _)| name)
        .collect();
    assert!(offenders.is_empty(), "literal colors in {offenders:?}; use cx.theme()");
}

#[test]
fn literal_sizes_do_not_grow() {
    let count: usize = all_sources().iter().map(|(_, text)| literal_calls(text, "px(")).sum();
    assert!(
        count <= PX_LITERAL_BUDGET,
        "{count} literal px() sizes, budget is {PX_LITERAL_BUDGET}; use a design token"
    );
}
