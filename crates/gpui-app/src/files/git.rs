use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use gpui_kit::Context;

use super::{workspace, Confirmation, FilesPanel};

#[derive(Clone)]
pub(super) struct GitStatus {
    pub(super) branch: String,
    pub(super) entries: Vec<GitEntry>,
    staged_snapshot: Vec<u8>,
}

#[derive(Clone)]
pub(super) struct GitEntry {
    pub(super) relative: PathBuf,
    pub(super) code: String,
}

impl GitEntry {
    pub(super) fn staged(&self) -> bool {
        !matches!(self.code.as_bytes()[0], b' ' | b'?' | b'!')
    }

    pub(super) fn unstaged(&self) -> bool {
        !matches!(self.code.as_bytes()[1], b' ' | b'!')
    }
}

pub(super) struct GitDiff {
    pub(super) relative: PathBuf,
    pub(super) text: String,
}

pub(super) enum Change {
    Stage(PathBuf),
    Unstage(PathBuf),
    Commit { message: String, status: GitStatus },
}

impl FilesPanel {
    pub(super) fn probe_git_branch(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root() else { return };
        if self.git_branch_probed_root.as_ref() == Some(&root) {
            return;
        }
        self.git_branch_probed_root = Some(root.clone());
        let task = cx.background_executor().spawn(async move { probe_branch(&root) });
        cx.spawn(async move |this, cx| {
            let detected = task.await;
            let _ = this.update(cx, |this, cx| {
                this.git_branch = detected;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn refresh_git(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root() else { return };
        if !self.git_enabled || self.blocked() {
            return;
        }
        self.git_status = None;
        self.git_diff = None;
        self.run(
            "Reading Git status…",
            move || status(&root),
            |this, status| {
                this.git_branch = (!status.branch.is_empty()).then(|| status.branch.clone());
                this.git_status = Some(status);
            },
            cx,
        );
    }

    pub(super) fn show_diff(&mut self, entry: GitEntry, cx: &mut Context<Self>) {
        let Some(root) = self.root() else { return };
        if !self.git_enabled || self.blocked() {
            return;
        }
        self.git_diff = None;
        self.run(
            "Reading Git diff…",
            move || diff(&root, entry),
            |this, diff| {
                this.git_diff = Some(diff);
            },
            cx,
        );
    }

    pub(super) fn request_commit(&mut self, cx: &mut Context<Self>) {
        if self.blocked() {
            return;
        }
        let (Some(input), Some(status)) = (&self.git_message, &self.git_status) else {
            return;
        };
        let message = input.read(cx).value().trim().to_owned();
        let lower = message.to_ascii_lowercase();
        self.error = if message.is_empty() {
            Some("Enter a commit message.".to_owned())
        } else if ["password=", "pwd=", "secret=", "private_key"]
            .iter()
            .any(|needle| lower.contains(*needle))
        {
            Some("Commit message looks like it contains secret material.".to_owned())
        } else if !status.entries.iter().any(GitEntry::staged) {
            Some("Stage at least one change first.".to_owned())
        } else {
            self.confirmation = Some(Confirmation::Commit {
                message,
                status: status.clone(),
            });
            None
        };
        cx.notify();
    }

    pub(super) fn change_git(&mut self, change: Change, cx: &mut Context<Self>) {
        let Some(root) = self.root() else { return };
        if !self.git_enabled || self.blocked() {
            return;
        }
        self.git_status = None;
        self.git_diff = None;
        self.run(
            "Updating Git…",
            move || {
                let result = apply_change(&root, change);
                Ok((result, status(&root)))
            },
            |this, (result, refreshed)| {
                match result {
                    Ok(notice) => this.notice = Some(notice),
                    Err(error) => this.error = Some(error),
                }
                match refreshed {
                    Ok(status) => this.git_status = Some(status),
                    Err(error) => {
                        let detail = format!("Could not refresh Git status: {error}");
                        let previous = this.error.take();
                        this.error =
                            Some(previous.map_or_else(|| detail.clone(), |error| format!("{error}\n{detail}")));
                    }
                }
            },
            cx,
        );
    }
}

pub(super) fn probe_branch(root: &Path) -> Option<String> {
    check_repository(root).ok()?;
    branch(root).ok().filter(|name| !name.is_empty())
}

pub(crate) fn quick_git_branch_from_head(root: &Path) -> Option<String> {
    let mut current = Some(root);
    for _ in 0..6 {
        let dir = current?;
        let dot_git = dir.join(".git");
        let head_path = if dot_git.is_dir() {
            dot_git.join("HEAD")
        } else if dot_git.is_file() {
            let content = std::fs::read_to_string(&dot_git).ok()?;
            let git_dir = content.trim().strip_prefix("gitdir:")?.trim();
            let resolved = dir.join(git_dir);
            resolved.join("HEAD")
        } else {
            current = dir.parent();
            continue;
        };
        if let Ok(head) = std::fs::read_to_string(&head_path) {
            return parse_git_head(&head);
        }
        current = dir.parent();
    }
    None
}

pub(crate) fn parse_git_head(head: &str) -> Option<String> {
    let trimmed = head.trim();
    if let Some(ref_path) = trimmed.strip_prefix("ref:") {
        let target = ref_path.trim();
        let branch = target.strip_prefix("refs/heads/").unwrap_or(target);
        return (!branch.is_empty()).then(|| branch.to_owned());
    }
    (trimmed.len() >= 7).then(|| trimmed[..7].to_owned())
}

fn status(root: &Path) -> Result<GitStatus, String> {
    check_repository(root)?;
    let branch = branch(root)?;
    let porcelain = git(
        root,
        [
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
        ],
    )?;
    let mut entries = Vec::new();
    for record in porcelain.split(|byte| *byte == 0).filter(|record| !record.is_empty()) {
        let record = std::str::from_utf8(record).map_err(|_| "Git returned a non-UTF-8 path.".to_owned())?;
        let (Some(code), Some(path)) = (record.get(..2), record.get(3..)) else {
            return Err("Git returned an invalid status entry.".to_owned());
        };
        let relative = PathBuf::from(path);
        if relative.as_os_str().is_empty()
            || !relative
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
        {
            return Err("Git returned a path outside the workspace.".to_owned());
        }
        entries.push(GitEntry {
            relative,
            code: code.to_owned(),
        });
    }
    let staged_snapshot = staged_snapshot(root)?;
    Ok(GitStatus {
        branch,
        entries,
        staged_snapshot,
    })
}

fn diff(root: &Path, entry: GitEntry) -> Result<GitDiff, String> {
    check_repository(root)?;
    let relative = entry.relative;
    let text = if entry.code == "??" {
        let path = workspace::checked_path(root, &relative)?;
        workspace::read_text(&path, 1024 * 1024)?
            .unwrap_or_else(|| "Preview requires a UTF-8 file no larger than 1 MiB.".to_owned())
    } else {
        let mut text = String::new();
        for (show, comparison, title) in [
            (entry.code.as_bytes()[0] != b' ', "--cached", "Staged"),
            (entry.code.as_bytes()[1] != b' ', "--no-relative", "Working tree"),
        ] {
            if show {
                let bytes = git(
                    root,
                    [
                        OsStr::new("diff"),
                        OsStr::new("--no-ext-diff"),
                        OsStr::new("--no-textconv"),
                        OsStr::new(comparison),
                        OsStr::new("--"),
                        relative.as_os_str(),
                    ],
                )?;
                if !bytes.is_empty() {
                    text.push_str(title);
                    text.push('\n');
                    text.push_str(&String::from_utf8_lossy(&bytes[..bytes.len().min(256 * 1024)]));
                    if bytes.len() > 256 * 1024 {
                        text.push_str("\n[Diff preview truncated]");
                    }
                    text.push('\n');
                }
            }
        }
        text
    };
    Ok(GitDiff { relative, text })
}

fn apply_change(root: &Path, change: Change) -> Result<String, String> {
    check_repository(root)?;
    match change {
        Change::Stage(path) => {
            git(root, [OsStr::new("add"), OsStr::new("--"), path.as_os_str()])?;
            Ok(format!("Staged {}", path.display()))
        }
        Change::Unstage(path) => {
            git(
                root,
                [
                    OsStr::new("reset"),
                    OsStr::new("--quiet"),
                    OsStr::new("--"),
                    path.as_os_str(),
                ],
            )?;
            Ok(format!("Unstaged {}", path.display()))
        }
        Change::Commit { message, status } => {
            if branch(root)? != status.branch || staged_snapshot(root)? != status.staged_snapshot {
                return Err("The branch or staged changes changed. Review them and confirm again.".to_owned());
            }
            git(root, ["commit", "-m", message.as_str()])?;
            Ok("Committed staged changes.".to_owned())
        }
    }
}

fn branch(root: &Path) -> Result<String, String> {
    let name = git(root, ["symbolic-ref", "--quiet", "--short", "HEAD"])
        .or_else(|_| git(root, ["rev-parse", "--short", "HEAD"]))?;
    Ok(String::from_utf8_lossy(&name).trim_end().to_owned())
}

fn staged_snapshot(root: &Path) -> Result<Vec<u8>, String> {
    git(root, ["diff", "--cached", "--raw", "--no-abbrev", "--no-renames", "-z"])
}

fn check_repository(root: &Path) -> Result<(), String> {
    workspace::check_root(root)?;
    let prefix = git(root, ["rev-parse", "--is-inside-work-tree", "--show-prefix"])?;
    if prefix != b"true\n\n" {
        return Err("Open the top-level Git worktree folder to use Git here.".to_owned());
    }
    Ok(())
}

fn git<I, S>(root: &Path, args: I) -> Result<Vec<u8>, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let output = Command::new("git")
        .args(["--no-pager", "--literal-pathspecs", "-c", "core.fsmonitor=false"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .current_dir(root)
        .output()
        .map_err(|error| format!("Could not run Git: {error}"))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let detail = String::from_utf8_lossy(&output.stderr);
    Err(if detail.trim().is_empty() {
        format!("Git command failed ({})", output.status)
    } else {
        detail.trim().to_owned()
    })
}

#[cfg(test)]
#[path = "tests/git_tests.rs"]
mod tests;
