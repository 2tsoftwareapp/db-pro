use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::Input,
    label::Label,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{Context, Div, ParentElement as _, Styled as _, div, px};

use super::git::{Change, GitEntry};
use super::view::{column, controls};
use super::{FilesPanel, workspace};

impl FilesPanel {
    pub(super) fn git_view(&self, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        if !self.git_enabled {
            return column()
                .child(
                    Label::new("Enable Git for this folder only if you trust its Git configuration and hooks.")
                        .text_color(muted),
                )
                .child(
                    controls().child(
                        Button::new("workspace-enable-git")
                            .primary()
                            .label("Enable Git")
                            .disabled(self.blocked())
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !this.blocked() {
                                    this.git_enabled = true;
                                    this.refresh_git(cx);
                                }
                            })),
                    ),
                );
        }

        let Some(status) = &self.git_status else {
            let mut view = column();
            if self.busy.is_none() && self.error.is_none() {
                view = view.child(Label::new("Refresh to load Git status.").text_color(muted));
            }
            return view;
        };
        let mut view = column().child(Label::new(format!("Branch: {}", status.branch)).text_color(muted));
        if status.entries.is_empty() {
            return view.child(Label::new("No changed paths.").text_color(muted));
        }
        if let Some(input) = &self.git_message {
            let can_commit = status.entries.iter().any(GitEntry::staged);
            view = view.child(
                controls()
                    .child(div().w(px(260.)).child(Input::new(input).disabled(self.blocked())))
                    .child(
                        Button::new("workspace-commit")
                            .primary()
                            .label("Review commit")
                            .disabled(self.blocked() || !can_commit)
                            .on_click(cx.listener(|this, _, _, cx| this.request_commit(cx))),
                    ),
            );
        }
        if let Some(diff) = &self.git_diff {
            view = view.child(
                column()
                    .child(
                        controls()
                            .child(Label::new(format!("Diff: {}", diff.relative.display())))
                            .child(
                                Button::new("workspace-close-diff")
                                    .secondary()
                                    .label("Close diff")
                                    .disabled(self.blocked())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.git_diff = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .font_family("monospace")
                            .text_sm()
                            .child(Label::new(if diff.text.is_empty() {
                                "No diff.".to_owned()
                            } else {
                                diff.text.clone()
                            })),
                    ),
            );
        }
        for (index, entry) in status.entries.iter().enumerate() {
            view = view.child(self.git_row(index, entry, cx));
        }
        view
    }

    fn git_row(&self, index: usize, entry: &GitEntry, cx: &mut Context<Self>) -> Div {
        let diff_target = entry.clone();
        let stage_target = entry.relative.clone();
        let unstage_target = entry.relative.clone();
        let open_target = entry.relative.clone();
        // A staged deletion has no worktree file unless the path was recreated.
        let can_open = workspace::is_sql(&open_target) && !entry.code.contains('D');
        controls()
            .child(
                Label::new(entry.code.clone())
                    .id(("workspace-git-code", index))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(Label::new(entry.relative.display().to_string()).id(("workspace-git-path", index)))
            .child(
                Button::new(("workspace-git-diff", index))
                    .ghost()
                    .label("Diff")
                    .disabled(self.blocked())
                    .on_click(cx.listener(move |this, _, _, cx| this.show_diff(diff_target.clone(), cx))),
            )
            .when(entry.unstaged(), |row| {
                row.child(
                    Button::new(("workspace-git-stage", index))
                        .secondary()
                        .label("Stage")
                        .disabled(self.blocked())
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.change_git(Change::Stage(stage_target.clone()), cx)),
                        ),
                )
            })
            .when(entry.staged(), |row| {
                row.child(
                    Button::new(("workspace-git-unstage", index))
                        .secondary()
                        .label("Unstage")
                        .disabled(self.blocked())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change_git(Change::Unstage(unstage_target.clone()), cx)
                        })),
                )
            })
            .when(can_open, |row| {
                row.child(
                    Button::new(("workspace-git-open", index))
                        .ghost()
                        .label("Open SQL")
                        .disabled(self.blocked())
                        .on_click(cx.listener(move |this, _, _, cx| this.open_sql(open_target.clone(), cx))),
                )
            })
    }
}
