use std::path::Path;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    label::Label,
    scroll::ScrollableElement as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render, Styled as _, Window, div, px,
};

use super::{Confirmation, FileNode, FilesPanel, Tab, workspace};

impl Render for FilesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_loaded(cx);
        self.ensure_inputs(window, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .gap_3()
            .child(self.header(cx))
            .when_some(self.error.clone(), |view, error| {
                view.child(Label::new(error).text_color(cx.theme().danger))
            })
            .when_some(
                self.busy.or(self.picking.then_some("Choosing folder…")),
                |view, status| view.child(Label::new(status).text_color(cx.theme().muted_foreground)),
            )
            .when_some(self.notice.clone(), |view, notice| {
                view.child(Label::new(notice).text_color(cx.theme().muted_foreground))
            })
            .child(self.confirmation_view(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(match self.tab {
                        Tab::Files => self.files_view(cx),
                        Tab::Search => self.search_view(cx),
                        Tab::Git => self.git_view(cx),
                    }),
            )
    }
}

impl FilesPanel {
    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.create_name.is_some() {
            return;
        }
        self.create_name = Some(cx.new(|cx| InputState::new(window, cx).placeholder("Name")));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search file contents"));
        cx.subscribe(&search, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.search_result = None;
                cx.notify();
            }
        })
        .detach();
        self.search_query = Some(search);
        self.git_message = Some(cx.new(|cx| InputState::new(window, cx).placeholder("Commit message")));
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        let mut header = column().child(
            controls()
                .child(Label::new("Workspace files"))
                .child(
                    Button::new("workspace-pick")
                        .primary()
                        .label("Open folder…")
                        .disabled(self.blocked())
                        .on_click(cx.listener(|this, _, _, cx| this.pick_folder(cx))),
                )
                .when(self.workspace.is_some(), |row| {
                    row.child(
                        Button::new("workspace-refresh")
                            .secondary()
                            .label(if self.tab == Tab::Git { "Refresh Git" } else { "Refresh" })
                            .disabled(self.blocked() || (self.tab == Tab::Git && !self.git_enabled))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(root) = this.root() {
                                    if this.tab == Tab::Git {
                                        this.refresh_git(cx);
                                    } else {
                                        this.load(root, cx);
                                    }
                                }
                            })),
                    )
                    .child(
                        Button::new("workspace-close")
                            .secondary()
                            .label("Close folder")
                            .disabled(self.blocked())
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    )
                }),
        );
        if let Some(workspace) = &self.workspace {
            header = header
                .child(Label::new(workspace.root.display().to_string()).text_color(cx.theme().muted_foreground))
                .child(
                    controls()
                        .child(self.tab_button(Tab::Files, "Files", cx))
                        .child(self.tab_button(Tab::Search, "Search", cx))
                        .child(self.tab_button(Tab::Git, "Git", cx)),
                );
        }
        header
    }

    fn tab_button(&self, tab: Tab, label: &'static str, cx: &mut Context<Self>) -> Button {
        let button = Button::new(("workspace-tab", tab as usize))
            .label(label)
            .disabled(self.blocked());
        let button = if self.tab == tab {
            button.primary()
        } else {
            button.secondary()
        };
        button.on_click(cx.listener(move |this, _, _, cx| {
            if this.blocked() {
                return;
            }
            let changed = this.tab != tab;
            this.tab = tab;
            this.error = None;
            this.notice = None;
            if changed && tab == Tab::Git && this.git_enabled && this.git_status.is_none() {
                this.refresh_git(cx);
            }
            cx.notify();
        }))
    }

    fn files_view(&self, cx: &mut Context<Self>) -> Div {
        let mut view = column();
        let Some(workspace) = &self.workspace else {
            if self.busy.is_none() && !self.picking {
                view = view.child(
                    Label::new("Open a folder to browse its SQL and project files.")
                        .text_color(cx.theme().muted_foreground),
                );
            }
            if !self.recent.is_empty() {
                view = view.child(Label::new("Recent folders"));
                for (index, path) in self.recent.iter().enumerate() {
                    let target = path.clone();
                    view = view.child(
                        Button::new(("workspace-recent", index))
                            .secondary()
                            .label(path.display().to_string())
                            .disabled(self.blocked())
                            .on_click(cx.listener(move |this, _, _, cx| this.load(target.clone(), cx))),
                    );
                }
            }
            return view;
        };
        if let Some(input) = &self.create_name {
            view = view.child(
                controls()
                    .child(div().w(px(220.)).child(Input::new(input).disabled(self.blocked())))
                    .child(
                        Button::new("workspace-create-sql")
                            .secondary()
                            .label("New SQL file")
                            .disabled(self.blocked())
                            .on_click(cx.listener(|this, _, _, cx| this.create(false, cx))),
                    )
                    .child(
                        Button::new("workspace-create-directory")
                            .secondary()
                            .label("New folder")
                            .disabled(self.blocked())
                            .on_click(cx.listener(|this, _, _, cx| this.create(true, cx))),
                    ),
            );
        }
        if workspace.nodes.is_empty() {
            view = view.child(Label::new("No supported files or folders.").text_color(cx.theme().muted_foreground));
        }
        if workspace.limited {
            view = view.child(
                Label::new("Workspace listing is limited to 2,000 entries and 8 levels.")
                    .text_color(cx.theme().muted_foreground),
            );
        }
        let mut index = 0;
        view.child(self.tree(&workspace.nodes, 0, &mut index, cx))
    }

    fn tree(&self, nodes: &[FileNode], depth: usize, index: &mut usize, cx: &mut Context<Self>) -> Div {
        let mut tree = div().flex().flex_col().gap_1();
        for node in nodes {
            let row_index = *index;
            *index += 1;
            let name = node
                .relative
                .file_name()
                .unwrap_or(node.relative.as_os_str())
                .to_string_lossy();
            let is_directory = node.children.is_some();
            let expanded = self.expanded.contains(&node.relative);
            let path = node.relative.clone();
            let row = controls().pl(px(depth as f32 * 12.));
            let row = if is_directory {
                let label = format!("{} {name}", if expanded { "▾" } else { "▸" });
                row.child(
                    Button::new(("workspace-folder", row_index))
                        .ghost()
                        .label(label)
                        .disabled(self.blocked())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.blocked() {
                                if !this.expanded.remove(&path) {
                                    this.expanded.insert(path.clone());
                                }
                                cx.notify();
                            }
                        })),
                )
            } else if workspace::is_sql(&path) {
                row.child(
                    Button::new(("workspace-file", row_index))
                        .ghost()
                        .label(name.into_owned())
                        .disabled(self.blocked())
                        .on_click(cx.listener(move |this, _, _, cx| this.open_sql(path.clone(), cx))),
                )
            } else {
                row.child(Label::new(name.into_owned()).id(("workspace-file-label", row_index)))
            };
            let target = node.relative.clone();
            tree = tree.child(
                row.child(
                    Button::new(("workspace-delete", row_index))
                        .ghost()
                        .label("Delete")
                        .accessibility_label(format!("Delete {}", target.display()))
                        .disabled(self.blocked())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.blocked() {
                                this.confirmation = Some(Confirmation::Delete {
                                    relative: target.clone(),
                                    directory: is_directory,
                                });
                                cx.notify();
                            }
                        })),
                ),
            );
            if let Some(children) = node.children.as_ref().filter(|_| expanded) {
                tree = tree.child(self.tree(children, depth + 1, index, cx));
            }
        }
        tree
    }

    fn search_view(&self, cx: &mut Context<Self>) -> Div {
        let mut view = column();
        if let Some(input) = &self.search_query {
            view = view.child(
                controls()
                    .child(div().w(px(260.)).child(Input::new(input).disabled(self.blocked())))
                    .child(
                        Button::new("workspace-search-button")
                            .primary()
                            .label("Search")
                            .disabled(self.blocked() || input.read(cx).value().trim().is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.find(cx))),
                    ),
            );
        }
        let color = cx.theme().muted_foreground;
        let Some((query, hits)) = &self.search_result else {
            return view.child(Label::new("Search UTF-8 project files up to 1 MiB.").text_color(color));
        };
        if hits.is_empty() {
            return view.child(Label::new(format!("No matches for “{query}”.")).text_color(color));
        }
        view = view.child(
            Label::new(format!(
                "{}{} matches for “{query}”.",
                hits.len(),
                if hits.len() == 200 { "+" } else { "" }
            ))
            .text_color(color),
        );
        for (index, hit) in hits.iter().enumerate() {
            let label = format!("{}:{}", hit.relative.display(), hit.line);
            let target = hit.relative.clone();
            let row = controls();
            let row = if workspace::is_sql(&target) {
                row.child(
                    Button::new(("workspace-search-hit", index))
                        .ghost()
                        .label(label)
                        .disabled(self.blocked())
                        .on_click(cx.listener(move |this, _, _, cx| this.open_sql(target.clone(), cx))),
                )
            } else {
                row.child(Label::new(label).id(("workspace-search-result", index)))
            };
            view = view.child(
                row.child(
                    Label::new(hit.preview.clone())
                        .id(("workspace-search-preview", index))
                        .text_color(color),
                ),
            );
        }
        view
    }

    fn confirmation_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let (Some(confirmation), Some(root)) = (&self.confirmation, self.workspace.as_ref()) else {
            return div().into_any_element();
        };
        let color = cx.theme().warning;
        let (mut view, button) = match confirmation {
            Confirmation::Delete { relative, directory } => (
                column()
                    .child(Label::new(format!("Delete {}?", visible_path(&root.root.join(relative)))).text_color(color))
                    .when(*directory, |view| {
                        view.child(Label::new("Only empty folders can be deleted.").text_color(color))
                    }),
                Button::new("workspace-confirm").danger().label("Delete permanently"),
            ),
            Confirmation::Commit { message, status } => {
                let mut view = column()
                    .child(
                        Label::new(format!(
                            "Commit staged changes in {} on {}?",
                            visible_path(&root.root),
                            status.branch
                        ))
                        .text_color(color),
                    )
                    .child(Label::new(format!("Commit message: {message}")));
                for (index, entry) in status.entries.iter().filter(|entry| entry.staged()).enumerate() {
                    view = view.child(Label::new(visible_path(&entry.relative)).id(("workspace-commit-path", index)));
                }
                (
                    view,
                    Button::new("workspace-confirm")
                        .primary()
                        .label("Commit staged changes"),
                )
            }
        };
        view = view.child(
            controls()
                .child(button.on_click(cx.listener(|this, _, _, cx| this.confirm(cx))))
                .child(
                    Button::new("workspace-cancel")
                        .secondary()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirmation = None;
                            cx.notify();
                        })),
                ),
        );
        div()
            .max_h(px(220.))
            .overflow_y_scrollbar()
            .child(view)
            .into_any_element()
    }
}

fn visible_path(path: &Path) -> String {
    format!("{path:?}")
}

pub(super) fn column() -> Div {
    div().flex().flex_col().gap_2()
}

pub(super) fn controls() -> Div {
    div().flex().flex_wrap().items_center().gap_2()
}
