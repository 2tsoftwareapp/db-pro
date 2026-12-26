//! Result Snapshot & Compare (Stitch screens 40, 41, 46–49): capture a query
//! result as a local, named snapshot; pick an Expected and an Actual
//! snapshot; validate their key before anything is compared; diff them
//! row-by-row; and export a masked, provenance-stamped evidence file.
//!
//! Everything here is local-only: no database connection, no network call,
//! no implicit re-run. A snapshot is imported from a CSV export (the app
//! already writes one from the Query Editor's Export action), never
//! captured by re-running a query, so a snapshot can never silently drift
//! from what a tester actually looked at.

use std::collections::BTreeSet;
use std::path::PathBuf;

use chrono::Utc;
use gpui_kit::component::input::InputState;
use gpui_kit::{AppContext as _, Context, Entity, Window};

mod diff;
mod evidence;
mod model;
mod view;

use diff::{compute_diff, preflight as run_preflight, ComparisonPreflight, RowDiff, RowDiffState};
use evidence::{build_evidence, write_evidence, EvidenceOptions};
use model::{
    delete_snapshot, import_csv, list_snapshots, load_snapshot, save_snapshot, snapshots_dir, SnapshotMeta,
    SnapshotRecord,
};

const DEFAULT_ROW_LIMIT: usize = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Library,
    Preflight,
    Compare,
}

pub(crate) struct SnapshotComparePanel {
    started: bool,
    step: Step,

    snapshots: Vec<SnapshotMeta>,
    list_error: Option<String>,

    import_path: Option<Entity<InputState>>,
    import_name: Option<Entity<InputState>>,
    import_source_label: Option<Entity<InputState>>,
    import_key_columns: Option<Entity<InputState>>,
    import_preview: Option<SnapshotRecord>,
    import_error: Option<String>,

    expected_path: Option<PathBuf>,
    actual_path: Option<PathBuf>,
    expected: Option<SnapshotRecord>,
    actual: Option<SnapshotRecord>,

    preflight: Option<ComparisonPreflight>,
    diffs: Vec<RowDiff>,
    diff_filter: Option<RowDiffState>,
    selected_row: Option<usize>,

    unmasked_columns: BTreeSet<String>,
    include_matched_in_evidence: bool,
    tester_note: Option<Entity<InputState>>,
    export_result: Option<Result<PathBuf, String>>,
}

impl SnapshotComparePanel {
    pub(crate) fn new() -> Self {
        Self {
            started: false,
            step: Step::Library,
            snapshots: Vec::new(),
            list_error: None,
            import_path: None,
            import_name: None,
            import_source_label: None,
            import_key_columns: None,
            import_preview: None,
            import_error: None,
            expected_path: None,
            actual_path: None,
            expected: None,
            actual: None,
            preflight: None,
            diffs: Vec::new(),
            diff_filter: None,
            selected_row: None,
            unmasked_columns: BTreeSet::new(),
            include_matched_in_evidence: false,
            tester_note: None,
            export_result: None,
        }
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.started {
            return;
        }
        self.started = true;
        self.refresh_list();
        cx.notify();
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.import_path.is_none() {
            self.import_path = Some(cx.new(|cx| InputState::new(window, cx).placeholder("/path/to/export.csv")));
            self.import_name = Some(cx.new(|cx| InputState::new(window, cx).placeholder("Snapshot name")));
            self.import_source_label =
                Some(cx.new(|cx| InputState::new(window, cx).placeholder("Environment · connection · query")));
            self.import_key_columns =
                Some(cx.new(|cx| InputState::new(window, cx).placeholder("Key column(s), comma-separated")));
            self.tester_note =
                Some(cx.new(|cx| InputState::new(window, cx).placeholder("Tester note (included in evidence)")));
        }
    }

    /// Picks a CSV file path only — never reads its bytes here. The file is
    /// parsed (and its NULL/empty distinction decided) only on "Load file",
    /// so browsing never silently imports anything.
    fn browse_csv(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let dialog = rfd::AsyncFileDialog::new()
                .set_title("Choose CSV export")
                .add_filter("CSV", &["csv"]);
            let Some(file) = dialog.pick_file().await else { return };
            let path = file.path().display().to_string();
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(input) = this.import_path.clone() {
                    input.update(cx, |state, cx| state.set_value(path, window, cx));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn refresh_list(&mut self) {
        match list_snapshots() {
            Ok(list) => {
                self.snapshots = list;
                self.list_error = None;
            }
            Err(error) => self.list_error = Some(error),
        }
    }

    fn do_import(&mut self, cx: &mut Context<Self>) {
        let Some(path_input) = &self.import_path else { return };
        let path = path_input.read(cx).value().trim().to_owned();
        let name = self
            .import_name
            .as_ref()
            .map_or(String::new(), |e| e.read(cx).value().trim().to_owned());
        let source_label = self
            .import_source_label
            .as_ref()
            .map_or(String::new(), |e| e.read(cx).value().trim().to_owned());
        let key_columns: Vec<String> = self
            .import_key_columns
            .as_ref()
            .map_or(String::new(), |e| e.read(cx).value().to_string())
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if path.is_empty() {
            self.import_error = Some("Enter the path to a CSV export.".to_owned());
            cx.notify();
            return;
        }
        if name.is_empty() {
            self.import_error = Some("Name the snapshot so it can be found later.".to_owned());
            cx.notify();
            return;
        }
        match import_csv(std::path::Path::new(&path), DEFAULT_ROW_LIMIT) {
            Ok(imported) => {
                let unknown_keys: Vec<&String> = key_columns.iter().filter(|k| !imported.columns.contains(k)).collect();
                if !unknown_keys.is_empty() {
                    self.import_error = Some(format!(
                        "Key column(s) not found in the CSV header: {}",
                        unknown_keys.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
                    ));
                    self.import_preview = None;
                } else {
                    self.import_error = None;
                    self.import_preview = Some(SnapshotRecord {
                        name,
                        created_at: Utc::now().to_rfc3339(),
                        source_label,
                        key_columns,
                        columns: imported.columns,
                        rows: imported.rows,
                        row_limit: DEFAULT_ROW_LIMIT,
                        truncated: imported.truncated,
                    });
                }
            }
            Err(error) => {
                self.import_error = Some(error);
                self.import_preview = None;
            }
        }
        cx.notify();
    }

    fn confirm_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(record) = self.import_preview.clone() else {
            return;
        };
        match save_snapshot(&record) {
            Ok(_path) => {
                self.import_preview = None;
                self.refresh_list();
                if let Some(input) = self.import_path.clone() {
                    input.update(cx, |state, cx| state.set_value("", window, cx));
                }
            }
            Err(error) => self.import_error = Some(error),
        }
        cx.notify();
    }

    fn cancel_import(&mut self, cx: &mut Context<Self>) {
        self.import_preview = None;
        self.import_error = None;
        cx.notify();
    }

    fn delete(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Err(error) = delete_snapshot(&path) {
            self.list_error = Some(error);
        }
        let mut selection_changed = false;
        if self.expected_path.as_ref() == Some(&path) {
            self.expected = None;
            self.expected_path = None;
            selection_changed = true;
        }
        if self.actual_path.as_ref() == Some(&path) {
            self.actual = None;
            self.actual_path = None;
            selection_changed = true;
        }
        self.refresh_list();
        if selection_changed {
            self.recompute();
        }
        cx.notify();
    }

    fn choose(&mut self, path: PathBuf, as_expected: bool, cx: &mut Context<Self>) {
        match load_snapshot(&path) {
            Ok(record) => {
                if as_expected {
                    self.expected = Some(record);
                    self.expected_path = Some(path);
                } else {
                    self.actual = Some(record);
                    self.actual_path = Some(path);
                }
                self.list_error = None;
            }
            Err(error) => self.list_error = Some(error),
        }
        self.recompute();
        cx.notify();
    }

    fn swap(&mut self, cx: &mut Context<Self>) {
        std::mem::swap(&mut self.expected, &mut self.actual);
        std::mem::swap(&mut self.expected_path, &mut self.actual_path);
        self.recompute();
        cx.notify();
    }

    fn recompute(&mut self) {
        self.diffs = Vec::new();
        self.diff_filter = None;
        self.selected_row = None;
        self.export_result = None;
        let (Some(expected), Some(actual)) = (&self.expected, &self.actual) else {
            self.preflight = None;
            self.step = Step::Library;
            return;
        };
        let preflight = run_preflight(expected, actual);
        self.step = Step::Preflight;
        self.preflight = Some(preflight);
    }

    fn continue_to_compare(&mut self, cx: &mut Context<Self>) {
        let Some(preflight) = &self.preflight else { return };
        if preflight.is_blocked() {
            return;
        }
        if let (Some(expected), Some(actual)) = (&self.expected, &self.actual) {
            self.diffs = compute_diff(expected, actual, preflight);
            self.unmasked_columns.clear();
            self.step = Step::Compare;
        }
        cx.notify();
    }

    fn back_to_library(&mut self, cx: &mut Context<Self>) {
        self.step = Step::Library;
        cx.notify();
    }

    fn set_diff_filter(&mut self, filter: Option<RowDiffState>, cx: &mut Context<Self>) {
        self.diff_filter = filter;
        self.selected_row = None;
        cx.notify();
    }

    fn select_row(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected_row = if self.selected_row == Some(index) {
            None
        } else {
            Some(index)
        };
        cx.notify();
    }

    fn toggle_unmask(&mut self, column: String, cx: &mut Context<Self>) {
        if !self.unmasked_columns.remove(&column) {
            self.unmasked_columns.insert(column);
        }
        cx.notify();
    }

    fn toggle_include_matched(&mut self, cx: &mut Context<Self>) {
        self.include_matched_in_evidence = !self.include_matched_in_evidence;
        cx.notify();
    }

    fn export_evidence(&mut self, cx: &mut Context<Self>) {
        let (Some(expected), Some(actual), Some(preflight)) = (&self.expected, &self.actual, &self.preflight) else {
            return;
        };
        let note = self
            .tester_note
            .as_ref()
            .map_or(String::new(), |e| e.read(cx).value().to_string());
        let options = EvidenceOptions {
            unmasked_columns: &self.unmasked_columns,
            tester_note: &note,
            include_matched: self.include_matched_in_evidence,
        };
        let document = build_evidence(expected, actual, preflight, &self.diffs, &options);
        let dir = snapshots_dir().join("evidence");
        let file_name = format!("{}-vs-{}-{}.json", expected.name, actual.name, Utc::now().timestamp());
        let path = dir.join(sanitize_file_name(&file_name));
        let result = std::fs::create_dir_all(&dir)
            .map_err(|error| format!("create {}: {error}", dir.display()))
            .and_then(|()| write_evidence(&path, &document).map(|()| path.clone()));
        self.export_result = Some(result);
        cx.notify();
    }
}

fn sanitize_file_name(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "snapshot_compare/tests/sanitize_tests.rs"]
mod tests;
