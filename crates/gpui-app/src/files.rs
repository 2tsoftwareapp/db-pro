//! Local workspace browser. Opening SQL hands text to the owning editor.

use std::collections::HashSet;
use std::path::PathBuf;

use gpui_kit::component::input::InputState;
use gpui_kit::{Context, Entity};

mod git;
mod git_view;
mod view;
mod workspace;

pub(crate) use git::quick_git_branch_from_head;
use git::{GitDiff, GitStatus};
use workspace::{FileNode, SearchHit, Workspace};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Files,
    Search,
    Git,
}

enum Confirmation {
    Delete { relative: PathBuf, directory: bool },
    Commit { message: String, status: GitStatus },
}

#[derive(Default)]
pub(crate) struct FilesPanel {
    workspace: Option<Workspace>,
    recent: Vec<PathBuf>,
    expanded: HashSet<PathBuf>,
    tab: Tab,
    picking: bool,
    busy: Option<&'static str>,
    error: Option<String>,
    notice: Option<String>,
    confirmation: Option<Confirmation>,
    pending_sql: Option<(PathBuf, String)>,
    create_name: Option<Entity<InputState>>,
    search_query: Option<Entity<InputState>>,
    search_result: Option<(String, Vec<SearchHit>)>,
    git_message: Option<Entity<InputState>>,
    git_enabled: bool,
    git_status: Option<GitStatus>,
    git_diff: Option<GitDiff>,
    git_branch: Option<String>,
    git_branch_probed_root: Option<PathBuf>,
}

impl FilesPanel {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        self.probe_git_branch(cx);
    }

    pub(crate) fn take_sql(&mut self) -> Option<(PathBuf, String)> {
        self.pending_sql.take()
    }

    pub(crate) fn open_scratch_path(&mut self, path: PathBuf, sql: String) {
        self.pending_sql = Some((path, sql));
    }

    pub(crate) fn current_git_branch(&self) -> Option<&str> {
        self.git_status
            .as_ref()
            .map(|status| status.branch.as_str())
            .or(self.git_branch.as_deref())
            .filter(|branch| !branch.is_empty())
    }

    pub(crate) fn open_git_tab(&mut self, cx: &mut Context<Self>) {
        self.tab = Tab::Git;
        self.git_enabled = true;
        self.refresh_git(cx);
        cx.notify();
    }

    pub(crate) fn refresh_git_or_enable(&mut self, cx: &mut Context<Self>) {
        self.git_enabled = true;
        self.refresh_git(cx);
        cx.notify();
    }

    pub(crate) fn open_git_diff_view(&mut self, cx: &mut Context<Self>) {
        self.tab = Tab::Git;
        self.git_enabled = true;
        if let Some(first) = self
            .git_status
            .as_ref()
            .and_then(|status| status.entries.first())
            .cloned()
        {
            self.show_diff(first, cx);
        } else {
            self.refresh_git(cx);
        }
        cx.notify();
    }

    pub(crate) fn trigger_pick_folder(&mut self, cx: &mut Context<Self>) {
        self.pick_folder(cx);
    }

    pub(crate) fn workspace_file_paths(&self) -> Vec<String> {
        let Some(workspace) = &self.workspace else {
            return Vec::new();
        };
        let mut out = Vec::new();
        collect_file_paths(&workspace.nodes, &mut out, 500);
        for path in &mut out {
            *path = workspace.root.join(&*path).to_string_lossy().into_owned();
        }
        out
    }

    pub(crate) fn open_relative_path(&mut self, relative: &str, cx: &mut Context<Self>) {
        let path = PathBuf::from(relative);
        if workspace::is_sql(&path) {
            self.open_sql(path, cx);
        } else {
            self.notice = Some(format!("Selected workspace file: {relative}"));
            cx.notify();
        }
    }

    fn blocked(&self) -> bool {
        self.picking || self.busy.is_some() || self.confirmation.is_some()
    }

    fn pick_folder(&mut self, cx: &mut Context<Self>) {
        if self.blocked() {
            return;
        }
        self.picking = true;
        self.error = None;
        self.notice = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let selection = rfd::AsyncFileDialog::new()
                .set_title("Open workspace folder")
                .pick_folder()
                .await;
            let _ = this.update(cx, |this, cx| {
                this.picking = false;
                if let Some(folder) = selection {
                    this.load(folder.path().to_path_buf(), cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run<T: Send + 'static>(
        &mut self,
        label: &'static str,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
        apply: impl FnOnce(&mut Self, T) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.blocked() {
            return;
        }
        self.busy = Some(label);
        self.error = None;
        self.notice = None;
        let task = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(value) => apply(this, value),
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn load(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.run(
            "Loading workspace…",
            move || {
                let workspace = Workspace::load(&path)?;
                let branch = git::probe_branch(&workspace.root);
                Ok((workspace, branch))
            },
            |this, (workspace, branch)| {
                let root = workspace.root.clone();
                this.set_workspace(workspace);
                this.git_branch = branch;
                this.git_branch_probed_root = Some(root);
            },
            cx,
        );
    }

    fn set_workspace(&mut self, workspace: Workspace) {
        if self
            .workspace
            .as_ref()
            .is_none_or(|current| current.root != workspace.root)
        {
            self.expanded.clear();
            self.git_enabled = false;
            self.tab = Tab::Files;
        }
        self.recent.retain(|path| *path != workspace.root);
        self.recent.insert(0, workspace.root.clone());
        self.recent.truncate(12);
        self.workspace = Some(workspace);
        self.search_result = None;
        self.git_status = None;
        self.git_diff = None;
        self.git_branch = None;
        self.git_branch_probed_root = None;
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.blocked() {
            return;
        }
        self.workspace = None;
        self.expanded.clear();
        self.confirmation = None;
        self.pending_sql = None;
        self.search_result = None;
        self.git_enabled = false;
        self.git_status = None;
        self.git_diff = None;
        self.git_branch = None;
        self.git_branch_probed_root = None;
        self.error = None;
        self.notice = None;
        self.tab = Tab::Files;
        cx.notify();
    }

    fn open_sql(&mut self, relative: PathBuf, cx: &mut Context<Self>) {
        let Some(root) = self.root() else { return };
        if self.blocked() {
            return;
        }
        self.pending_sql = None;
        self.run(
            "Opening SQL…",
            move || workspace::open_sql(&root, &relative).map(|sql| (root.join(&relative), sql)),
            |this, file| this.pending_sql = Some(file),
            cx,
        );
    }

    fn create(&mut self, directory: bool, cx: &mut Context<Self>) {
        let Some(root) = self.root() else { return };
        let Some(input) = &self.create_name else { return };
        let name = input.read(cx).value().trim().to_owned();
        self.change_workspace(
            "Creating…",
            move |root| workspace::create(root, &name, directory),
            root,
            cx,
        );
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root() else { return };
        let Some(input) = &self.search_query else { return };
        let query = input.read(cx).value().trim().to_owned();
        if query.is_empty() || self.blocked() {
            return;
        }
        self.search_result = None;
        self.run(
            "Searching workspace…",
            move || workspace::search(&root, &query).map(|hits| (query, hits)),
            |this, result| this.search_result = Some(result),
            cx,
        );
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root() else { return };
        match self.confirmation.take() {
            Some(Confirmation::Delete { relative, directory }) => {
                self.change_workspace(
                    "Deleting…",
                    move |root| workspace::delete(root, &relative, directory),
                    root,
                    cx,
                );
            }
            Some(Confirmation::Commit { message, status }) => {
                self.change_git(git::Change::Commit { message, status }, cx);
            }
            None => {}
        }
    }

    fn change_workspace(
        &mut self,
        label: &'static str,
        change: impl FnOnce(&std::path::Path) -> Result<(), String> + Send + 'static,
        root: PathBuf,
        cx: &mut Context<Self>,
    ) {
        self.run(
            label,
            move || {
                change(&root)?;
                Ok(Workspace::load(&root))
            },
            |this, refreshed| {
                this.search_result = None;
                this.git_status = None;
                this.git_diff = None;
                match refreshed {
                    Ok(workspace) => this.set_workspace(workspace),
                    Err(error) => this.error = Some(format!("Change applied. Refresh failed: {error}")),
                }
            },
            cx,
        );
    }

    fn root(&self) -> Option<PathBuf> {
        self.workspace.as_ref().map(|workspace| workspace.root.clone())
    }
}

fn collect_file_paths(nodes: &[FileNode], out: &mut Vec<String>, limit: usize) {
    for node in nodes {
        if out.len() >= limit {
            break;
        }
        if let Some(children) = &node.children {
            collect_file_paths(children, out, limit);
        } else {
            out.push(node.relative.to_string_lossy().replace('\\', "/"));
        }
    }
}
