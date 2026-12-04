use std::fs;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

const MAX_ENTRIES: usize = 2_000;
const MAX_DEPTH: usize = 8;
const MAX_SQL_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SEARCH_BYTES: u64 = 1024 * 1024;
const MAX_HITS: usize = 200;
const EXTENSIONS: &[&str] = &["sql", "md", "txt", "toml", "json", "yml", "yaml", "dbpro-nb"];

pub(super) struct Workspace {
    pub(super) root: PathBuf,
    pub(super) nodes: Vec<FileNode>,
    pub(super) limited: bool,
}

pub(super) struct FileNode {
    pub(super) relative: PathBuf,
    pub(super) children: Option<Vec<Self>>,
}

pub(super) struct SearchHit {
    pub(super) relative: PathBuf,
    pub(super) line: usize,
    pub(super) preview: String,
}

impl Workspace {
    pub(super) fn load(root: &Path) -> Result<Self, String> {
        let root = fs::canonicalize(root).map_err(|error| path_error(root, error))?;
        let mut entries = 0;
        let mut limited = false;
        let nodes = scan(&root, Path::new(""), 0, &mut entries, &mut limited)?;
        Ok(Self { root, nodes, limited })
    }
}

fn scan(
    root: &Path,
    relative: &Path,
    depth: usize,
    count: &mut usize,
    limited: &mut bool,
) -> Result<Vec<FileNode>, String> {
    if depth > MAX_DEPTH {
        *limited = true;
        return Ok(Vec::new());
    }
    let directory = root.join(relative);
    let mut entries = Vec::new();
    for entry in fs::read_dir(&directory).map_err(|error| path_error(&directory, error))? {
        let entry = entry.map_err(|error| path_error(&directory, error))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if (name.starts_with('.') && !matches!(name.as_str(), ".dbpro" | ".env.example" | ".sqlfluff"))
            || matches!(name.as_str(), "node_modules" | "target" | "dist" | "build")
        {
            continue;
        }
        let kind = entry.file_type().map_err(|error| path_error(&entry.path(), error))?;
        if kind.is_dir() || (kind.is_file() && indexable(&entry.path())) {
            entries.push((kind.is_dir(), name.to_lowercase(), entry.file_name()));
        }
        if entries.len() > MAX_ENTRIES {
            *limited = true;
            entries.pop();
            break;
        }
    }
    entries.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.cmp(&right.1))
            .then_with(|| left.2.cmp(&right.2))
    });
    let mut nodes = Vec::new();
    for (directory, _, name) in entries {
        if *count == MAX_ENTRIES {
            *limited = true;
            break;
        }
        *count += 1;
        let relative = relative.join(name);
        let children = if directory {
            // Recheck the directory before descending in case it changed during enumeration.
            checked_path(root, &relative)?;
            Some(scan(root, &relative, depth + 1, count, limited)?)
        } else {
            None
        };
        nodes.push(FileNode { relative, children });
    }
    Ok(nodes)
}

fn indexable(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| EXTENSIONS.iter().any(|allowed| ext.eq_ignore_ascii_case(allowed)))
}

pub(super) fn is_sql(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sql"))
}

pub(super) fn check_root(root: &Path) -> Result<(), String> {
    let resolved = fs::canonicalize(root).map_err(|error| path_error(root, error))?;
    if resolved != root || !resolved.is_dir() {
        return Err(format!("Workspace folder changed: {}", root.display()));
    }
    Ok(())
}

pub(super) fn checked_path(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    check_root(root)?;
    if relative.as_os_str().is_empty() {
        return Err("Choose a workspace entry.".to_owned());
    }
    let mut path = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err("Path escapes the workspace.".to_owned());
        };
        path.push(name);
        let metadata = fs::symlink_metadata(&path).map_err(|error| path_error(&path, error))?;
        if metadata.file_type().is_symlink() {
            return Err(format!("Symbolic links are unsupported: {}", path.display()));
        }
    }
    Ok(path)
}

pub(super) fn open_sql(root: &Path, relative: &Path) -> Result<String, String> {
    if !is_sql(relative) {
        return Err("Only SQL files can be opened in the editor.".to_owned());
    }
    let path = checked_path(root, relative)?;
    read_text(&path, MAX_SQL_BYTES)?
        .ok_or_else(|| format!("Expected a UTF-8 SQL file no larger than 64 MiB: {}", path.display()))
}

pub(super) fn read_text(path: &Path, limit: u64) -> Result<Option<String>, String> {
    let metadata = fs::symlink_metadata(path).map_err(|error| path_error(path, error))?;
    if !metadata.is_file() || metadata.len() > limit {
        return Ok(None);
    }
    let file = fs::File::open(path).map_err(|error| path_error(path, error))?;
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| path_error(path, error))?;
    if bytes.len() as u64 > limit {
        return Ok(None);
    }
    Ok(String::from_utf8(bytes).ok())
}

pub(super) fn create(root: &Path, name: &str, directory: bool) -> Result<(), String> {
    let mut components = Path::new(name).components();
    if !matches!(components.next(), Some(Component::Normal(part)) if part == std::ffi::OsStr::new(name))
        || components.next().is_some()
        || name.starts_with('.')
    {
        return Err("Enter a visible name with a single path component.".to_owned());
    }
    check_root(root)?;
    let mut path = root.join(name);
    if directory {
        return fs::create_dir(&path).map_err(|error| path_error(&path, error));
    }
    if !is_sql(&path) {
        path = root.join(format!("{name}.sql"));
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map(|_| ())
        .map_err(|error| path_error(&path, error))
}

pub(super) fn delete(root: &Path, relative: &Path, directory: bool) -> Result<(), String> {
    let path = checked_path(root, relative)?;
    let metadata = fs::symlink_metadata(&path).map_err(|error| path_error(&path, error))?;
    if directory && metadata.is_dir() {
        fs::remove_dir(&path)
    } else if !directory && metadata.is_file() {
        fs::remove_file(&path)
    } else {
        return Err(format!("Entry type changed: {}", path.display()));
    }
    .map_err(|error| path_error(&path, error))
}

pub(super) fn search(root: &Path, query: &str) -> Result<Vec<SearchHit>, String> {
    let workspace = Workspace::load(root)?;
    if workspace.root != root {
        return Err(format!("Workspace folder changed: {}", root.display()));
    }
    let mut hits = Vec::new();
    search_nodes(root, &workspace.nodes, &query.to_lowercase(), &mut hits)?;
    Ok(hits)
}

fn search_nodes(root: &Path, nodes: &[FileNode], query: &str, hits: &mut Vec<SearchHit>) -> Result<(), String> {
    for node in nodes {
        if hits.len() == MAX_HITS {
            break;
        }
        if let Some(children) = &node.children {
            search_nodes(root, children, query, hits)?;
            continue;
        }
        let path = checked_path(root, &node.relative)?;
        let Some(text) = read_text(&path, MAX_SEARCH_BYTES)? else {
            continue;
        };
        for (line, text) in text.lines().enumerate() {
            if text.to_lowercase().contains(query) {
                hits.push(SearchHit {
                    relative: node.relative.clone(),
                    line: line + 1,
                    preview: text.chars().take(160).collect(),
                });
                if hits.len() == MAX_HITS {
                    break;
                }
            }
        }
    }
    Ok(())
}

fn path_error(path: &Path, error: std::io::Error) -> String {
    format!("{}: {error}", path.display())
}
