//! Workspace session persistence & startup restore (`<data_dir>/gpui-session.json`).
//!
//! Stores only open connection IDs, active connection ID, query tab titles/SQL drafts/schema,
//! active section, and sidebar layout state — never secrets or query result sets.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::workspace_section::WorkspaceSection;

pub(crate) const SESSION_FILE_NAME: &str = "gpui-session.json";
const SESSION_VERSION: u32 = 1;
const SAVE_DEBOUNCE: Duration = Duration::from_millis(450);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedQueryTab {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) sql: String,
    #[serde(default)]
    pub(crate) selected_schema: Option<String>,
    #[serde(default)]
    pub(crate) file_path: Option<String>,
    #[serde(default = "default_query_row_limit")]
    pub(crate) query_row_limit: Option<u64>,
}

fn default_query_row_limit() -> Option<u64> {
    Some(200)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SavedConnectionWorkspace {
    pub(crate) connection_id: String,
    pub(crate) active_section: String,
    #[serde(default)]
    pub(crate) active_tab_index: usize,
    #[serde(default)]
    pub(crate) tabs: Vec<SavedQueryTab>,
    #[serde(default)]
    pub(crate) sidebar_collapsed: bool,
    #[serde(default)]
    pub(crate) sidebar_width: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub(crate) struct WorkspaceSession {
    #[serde(default = "default_version")]
    pub(crate) version: u32,
    #[serde(default)]
    pub(crate) open_connection_ids: Vec<String>,
    #[serde(default)]
    pub(crate) active_connection_id: Option<String>,
    #[serde(default)]
    pub(crate) workspaces: Vec<SavedConnectionWorkspace>,
    #[serde(default)]
    pub(crate) window_width: Option<f32>,
    #[serde(default)]
    pub(crate) window_height: Option<f32>,
}

fn default_version() -> u32 {
    SESSION_VERSION
}

impl WorkspaceSession {
    pub(crate) fn new(
        open_connection_ids: Vec<String>,
        active_connection_id: Option<String>,
        workspaces: Vec<SavedConnectionWorkspace>,
    ) -> Self {
        Self {
            version: SESSION_VERSION,
            open_connection_ids,
            active_connection_id,
            workspaces,
            window_width: None,
            window_height: None,
        }
    }

    pub(crate) fn with_window_size(mut self, size: Option<(f32, f32)>) -> Self {
        if let Some((w, h)) = size {
            if w.is_finite() && h.is_finite() && w >= 800.0 && h >= 560.0 {
                self.window_width = Some(w.round());
                self.window_height = Some(h.round());
            }
        }
        self
    }

    pub(crate) fn saved_window_size(&self) -> Option<(f32, f32)> {
        let (w, h) = (self.window_width?, self.window_height?);
        (w.is_finite() && h.is_finite() && (800.0..=3840.0).contains(&w) && (560.0..=2160.0).contains(&h))
            .then_some((w, h))
    }

    pub(crate) fn workspace_for(&self, connection_id: &str) -> Option<&SavedConnectionWorkspace> {
        self.workspaces.iter().find(|ws| ws.connection_id == connection_id)
    }

    /// Drops deleted connections gracefully while preserving surviving workspaces and fallback active selection.
    pub(crate) fn filter_available(&self, available_ids: &[&str]) -> Option<Self> {
        let valid: HashSet<&str> = available_ids.iter().copied().collect();
        let open_connection_ids: Vec<String> = self
            .open_connection_ids
            .iter()
            .filter(|id| valid.contains(id.as_str()))
            .cloned()
            .collect();
        if open_connection_ids.is_empty() {
            return None;
        }
        let open_set: HashSet<&str> = open_connection_ids.iter().map(String::as_str).collect();
        let workspaces: Vec<SavedConnectionWorkspace> = self
            .workspaces
            .iter()
            .filter(|ws| open_set.contains(ws.connection_id.as_str()))
            .cloned()
            .collect();
        let active_connection_id = self
            .active_connection_id
            .as_ref()
            .filter(|id| open_set.contains(id.as_str()))
            .cloned()
            .or_else(|| open_connection_ids.first().cloned());

        Some(Self {
            version: SESSION_VERSION,
            open_connection_ids,
            active_connection_id,
            workspaces,
            window_width: self.window_width,
            window_height: self.window_height,
        })
    }
}

pub(crate) fn session_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SESSION_FILE_NAME)
}

pub(crate) fn load_session(path: &Path) -> Option<WorkspaceSession> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<WorkspaceSession>(&raw).ok()
}

pub(crate) fn save_session_atomic(path: &Path, session: &WorkspaceSession) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(session).map_err(std::io::Error::other)?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, json)?;
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

pub(super) fn section_to_slug(section: WorkspaceSection) -> &'static str {
    match section {
        WorkspaceSection::Query => "query",
        WorkspaceSection::Builder => "builder",
        WorkspaceSection::Files => "files",
        WorkspaceSection::Agent => "agent",
        WorkspaceSection::Monitoring => "monitoring",
        WorkspaceSection::Security => "security",
        WorkspaceSection::Server => "server",
        WorkspaceSection::Objects => "objects",
        WorkspaceSection::Backup => "backup",
        WorkspaceSection::Compare => "compare",
        WorkspaceSection::Snapshots => "snapshots",
        WorkspaceSection::Data => "data",
        WorkspaceSection::Tasks => "tasks",
        WorkspaceSection::TestCheck => "test_check",
        WorkspaceSection::Settings => "settings",
    }
}

pub(super) fn section_from_slug(slug: &str) -> WorkspaceSection {
    match slug.trim().to_ascii_lowercase().as_str() {
        "builder" => WorkspaceSection::Builder,
        "files" => WorkspaceSection::Files,
        "agent" => WorkspaceSection::Agent,
        "monitoring" => WorkspaceSection::Monitoring,
        "security" => WorkspaceSection::Security,
        "server" => WorkspaceSection::Server,
        "objects" => WorkspaceSection::Objects,
        "backup" => WorkspaceSection::Backup,
        "compare" => WorkspaceSection::Compare,
        "snapshots" => WorkspaceSection::Snapshots,
        "data" => WorkspaceSection::Data,
        "tasks" => WorkspaceSection::Tasks,
        "test_check" => WorkspaceSection::TestCheck,
        "settings" => WorkspaceSection::Settings,
        _ => WorkspaceSection::Query,
    }
}

/// Tracks debounced persistence of the active `WorkspaceSession` without blocking the UI thread.
pub(crate) struct SessionSync {
    path: PathBuf,
    last_saved_json: String,
    pending: Option<(String, WorkspaceSession, Instant)>,
}

impl SessionSync {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            last_saved_json: String::new(),
            pending: None,
        }
    }

    pub(crate) fn observe(&mut self, session: WorkspaceSession) {
        let Ok(json) = serde_json::to_string(&session) else {
            return;
        };
        if json == self.last_saved_json {
            return;
        }
        if let Some((pending_json, _, _)) = &self.pending {
            if *pending_json == json {
                return;
            }
        }
        self.pending = Some((json, session, Instant::now()));
    }

    pub(crate) fn take_due(&mut self) -> Option<(PathBuf, WorkspaceSession)> {
        let (_, _, changed_at) = self.pending.as_ref()?;
        if changed_at.elapsed() < SAVE_DEBOUNCE {
            return None;
        }
        let (json, session, _) = self.pending.take()?;
        self.last_saved_json = json;
        Some((self.path.clone(), session))
    }

    pub(crate) fn flush_now(&mut self) {
        if let Some((json, session, _)) = self.pending.take() {
            if save_session_atomic(&self.path, &session).is_ok() {
                self.last_saved_json = json;
            }
        }
    }
}

impl Drop for SessionSync {
    fn drop(&mut self) {
        self.flush_now();
    }
}

#[cfg(test)]
#[path = "tests/session_restore_tests.rs"]
mod tests;
