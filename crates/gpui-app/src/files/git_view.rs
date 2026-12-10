use crate::app::tokens;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::Input,
    label::Label,
    scroll::ScrollableElement as _,
    tag::Tag,
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, Div, IntoElement as _, ParentElement as _, Styled as _};

use super::git::{Change, GitDiff, GitEntry, GitStatus};
use super::view::{column, controls};
use super::{workspace, FilesPanel};

impl FilesPanel {
    pub(super) fn git_view(&self, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        if !self.git_enabled {
            return column().child(self.render_git_opt_in(cx));
        }
        let Some(status) = &self.git_status else {
            let mut view = column();
            if self.busy.is_none() && self.error.is_none() {
                view = view.child(Label::new("Refresh to load Git status.").text_color(muted));
            }
            return view;
        };
        self.render_git_status(status, cx)
    }

    fn render_git_opt_in(&self, cx: &mut Context<Self>) -> AnyElement {
        GroupBox::new()
            .outline()
            .title("Git integration")
            .child(
                Alert::info(
                    "files-git-trust",
                    "Enable Git for this folder only if you trust its Git configuration and hooks.",
                )
                .small(),
            )
            .child(
                controls().child(
                    Button::new("workspace-enable-git")
                        .primary()
                        .small()
                        .icon(LucideIcon::GitBranch)
                        .label("Enable Git")
                        .disabled(self.blocked())
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.blocked() {
                                this.git_enabled = true;
                                this.refresh_git(cx);
                            }
                        })),
                ),
            )
            .into_any_element()
    }

    fn render_git_status(&self, status: &GitStatus, cx: &mut Context<Self>) -> Div {
        let mut group = GroupBox::new().outline().title("Git status").child(
            div().flex().items_center().gap_2().child(
                Tag::info()
                    .outline()
                    .xsmall()
                    .child(format!("Branch: {}", status.branch)),
            ),
        );
        if status.entries.is_empty() {
            return column()
                .child(group.child(Label::new("No changed paths.").text_color(cx.theme().muted_foreground)));
        }
        if let Some(input) = &self.git_message {
            let can_commit = status.entries.iter().any(GitEntry::staged);
            group = group.child(
                controls()
                    .child(div().w(px(260.)).child(Input::new(input).disabled(self.blocked())))
                    .child(
                        Button::new("workspace-commit")
                            .primary()
                            .small()
                            .label("Review commit")
                            .disabled(self.blocked() || !can_commit)
                            .on_click(cx.listener(|this, _, _, cx| this.request_commit(cx))),
                    ),
            );
        }
        if let Some(diff) = &self.git_diff {
            group = group.child(self.render_git_diff(diff, cx));
        }
        for (index, entry) in status.entries.iter().enumerate() {
            group = group.child(self.git_row(index, entry, cx));
        }
        column().child(group)
    }

    fn render_git_diff(&self, diff: &GitDiff, cx: &mut Context<Self>) -> AnyElement {
        let body = if diff.text.is_empty() {
            "No diff.".to_owned()
        } else {
            diff.text.clone()
        };
        column()
            .child(
                controls()
                    .child(Label::new(format!("Diff: {}", diff.relative.display())))
                    .child(
                        Button::new("workspace-close-diff")
                            .secondary()
                            .small()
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
                    .max_h(px(220.))
                    .w_full()
                    .p_2p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(cx.theme().border)
                    .overflow_y_scrollbar()
                    .font_family("monospace")
                    .text_size(tokens::text_caption())
                    .child(Label::new(body)),
            )
            .into_any_element()
    }

    fn git_row(&self, index: usize, entry: &GitEntry, cx: &mut Context<Self>) -> Div {
        controls()
            .justify_between()
            .w_full()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w(px(0.))
                    .flex_1()
                    .child(Tag::secondary().outline().xsmall().child(entry.code.clone()))
                    .child(Label::new(entry.relative.display().to_string()).id(("workspace-git-path", index))),
            )
            .child(self.git_row_actions(index, entry, cx))
    }

    fn git_row_actions(&self, index: usize, entry: &GitEntry, cx: &mut Context<Self>) -> AnyElement {
        let diff_target = entry.clone();
        let open_target = entry.relative.clone();
        // A staged deletion has no worktree file unless the path was recreated.
        let can_open = workspace::is_sql(&open_target) && !entry.code.contains('D');
        controls()
            .child(
                Button::new(("workspace-git-diff", index))
                    .ghost()
                    .small()
                    .label("Diff")
                    .disabled(self.blocked())
                    .on_click(cx.listener(move |this, _, _, cx| this.show_diff(diff_target.clone(), cx))),
            )
            .when(entry.unstaged(), |row| {
                row.child(self.git_stage_button((index, true), entry, cx))
            })
            .when(entry.staged(), |row| {
                row.child(self.git_stage_button((index, false), entry, cx))
            })
            .when(can_open, |row| {
                row.child(
                    Button::new(("workspace-git-open", index))
                        .ghost()
                        .small()
                        .label("Open SQL")
                        .disabled(self.blocked())
                        .on_click(cx.listener(move |this, _, _, cx| this.open_sql(open_target.clone(), cx))),
                )
            })
            .into_any_element()
    }

    fn git_stage_button(&self, key: (usize, bool), entry: &GitEntry, cx: &mut Context<Self>) -> Button {
        let (index, stage) = key;
        let target = entry.relative.clone();
        let (id, label) = if stage {
            (("workspace-git-stage", index), "Stage")
        } else {
            (("workspace-git-unstage", index), "Unstage")
        };
        Button::new(id)
            .secondary()
            .small()
            .label(label)
            .disabled(self.blocked())
            .on_click(cx.listener(move |this, _, _, cx| {
                let change = if stage {
                    Change::Stage(target.clone())
                } else {
                    Change::Unstage(target.clone())
                };
                this.change_git(change, cx);
            }))
    }
}
