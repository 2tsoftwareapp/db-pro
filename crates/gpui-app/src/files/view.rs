use crate::app::demo_db::{create_new_scratch_file, list_scratch_files, scratches_dir_path};
use crate::app::tokens;
use crate::ui::scoped;
use std::path::Path;

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    alert::Alert,
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    group_box::{GroupBox, GroupBoxVariants as _},
    input::{Input, InputEvent, InputState},
    label::Label,
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tab::{Tab, TabBar},
    tag::Tag,
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render, Styled as _, Window,
};

use super::workspace::SearchHit;
use super::{workspace, Confirmation, FileNode, FilesPanel, Tab as FilesTab};

const TABS: [(FilesTab, &str); 3] = [
    (FilesTab::Files, "Files"),
    (FilesTab::Search, "Search"),
    (FilesTab::Git, "Git"),
];

impl Render for FilesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_loaded(cx);
        self.ensure_inputs(window, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w(px(0.))
            .min_h(px(0.))
            .p_3()
            .gap_3()
            .child(self.header(cx))
            .child(self.render_tabs(cx))
            .child(self.render_feedback(cx))
            .child(self.confirmation_view(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .overflow_y_scrollbar()
                    .child(self.render_active_tab(cx)),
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

    fn render_active_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .pr_2()
            .child(match self.tab {
                FilesTab::Files => self.files_view(cx),
                FilesTab::Search => self.search_view(cx),
                FilesTab::Git => self.git_view(cx),
            })
            .into_any_element()
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let subtitle = self
            .workspace
            .as_ref()
            .map(|w| w.root.display().to_string())
            .unwrap_or_else(|| "Scratches & local project files".to_owned());
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_size(tokens::text_panel_title())
                            .font_semibold()
                            .child(Label::new("Files")),
                    )
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .truncate()
                            .child(Label::new(subtitle).text_color(cx.theme().muted_foreground)),
                    ),
            )
            .child(self.header_actions(cx))
            .into_any_element()
    }

    fn header_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.workspace.is_none() {
            return div().into_any_element();
        }
        controls()
            .child(
                Button::new("workspace-pick")
                    .secondary()
                    .small()
                    .icon(LucideIcon::FolderOpen)
                    .label("Open folder…")
                    .disabled(self.blocked())
                    .on_click(cx.listener(|this, _, _, cx| this.pick_folder(cx))),
            )
            .child(
                Button::new("workspace-refresh")
                    .secondary()
                    .small()
                    .icon(LucideIcon::RefreshCw)
                    .label(if self.tab == FilesTab::Git {
                        "Refresh Git"
                    } else {
                        "Refresh"
                    })
                    .disabled(self.blocked() || (self.tab == FilesTab::Git && !self.git_enabled))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(root) = this.root() {
                            if this.tab == FilesTab::Git {
                                this.refresh_git(cx);
                            } else {
                                this.load(root, cx);
                            }
                        }
                    })),
            )
            .child(
                Button::new("workspace-close")
                    .ghost()
                    .small()
                    .label("Close folder")
                    .disabled(self.blocked())
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            )
            .into_any_element()
    }

    fn render_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.workspace.is_none() {
            return div().into_any_element();
        }
        let selected = TABS.iter().position(|(tab, _)| *tab == self.tab).unwrap_or(0);
        div()
            .flex()
            .child(
                TabBar::new("workspace-files-tabs")
                    .segmented()
                    .selected_index(selected)
                    .children(TABS.iter().map(|(_, label)| Tab::new().label(*label)))
                    .on_click(cx.listener(|this, index: &usize, _, cx| {
                        if this.blocked() {
                            return;
                        }
                        if let Some((tab, _)) = TABS.get(*index) {
                            this.switch_tab(*tab, cx);
                        }
                    })),
            )
            .into_any_element()
    }

    fn switch_tab(&mut self, tab: FilesTab, cx: &mut Context<Self>) {
        let changed = self.tab != tab;
        self.tab = tab;
        self.error = None;
        self.notice = None;
        if changed && tab == FilesTab::Git && self.git_enabled && self.git_status.is_none() {
            self.refresh_git(cx);
        }
        cx.notify();
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1p5();
        if let Some(error) = &self.error {
            feedback = feedback.child(Alert::error("files-error", error.clone()).small());
        }
        if let Some(status) = self.busy.or(self.picking.then_some("Choosing folder…")) {
            feedback = feedback.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Spinner::new().xsmall().color(cx.theme().primary))
                    .child(Label::new(status).text_color(cx.theme().muted_foreground)),
            );
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(
                div()
                    .text_size(tokens::text_caption())
                    .child(Label::new(notice.clone()).text_color(cx.theme().muted_foreground)),
            );
        }
        feedback.into_any_element()
    }

    fn files_view(&self, cx: &mut Context<Self>) -> Div {
        let Some(workspace) = &self.workspace else {
            return self.render_no_workspace(cx).child(self.render_scratches_section(cx));
        };
        let mut group = GroupBox::new().outline().title("Project explorer");
        if let Some(input) = &self.create_name {
            group = group.child(self.render_create_controls(input, cx));
        }
        if workspace.limited {
            group = group.child(
                div().text_size(tokens::text_caption()).child(
                    Label::new("Workspace listing is limited to 2,000 entries and 8 levels.")
                        .text_color(cx.theme().muted_foreground),
                ),
            );
        }
        let body = if workspace.nodes.is_empty() {
            group.child(Label::new("No supported files or folders.").text_color(cx.theme().muted_foreground))
        } else {
            let mut cursor = TreeCursor { depth: 0, index: 0 };
            group.child(self.tree(&workspace.nodes, &mut cursor, cx))
        };
        column().child(body).child(self.render_scratches_section(cx))
    }

    fn render_no_workspace(&self, cx: &mut Context<Self>) -> Div {
        let mut view = column();
        if self.busy.is_none() && !self.picking {
            view = view.child(
                Empty::new()
                    .py_3()
                    .header(
                        EmptyHeader::new()
                            .media(
                                EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                                    Icon::new(LucideIcon::FolderOpen)
                                        .size(px(18.))
                                        .text_color(cx.theme().muted_foreground),
                                ),
                            )
                            .title(EmptyTitle::new().child(Label::new("No directory attached")))
                            .description(EmptyDescription::new().child(Label::new(
                                "Attach a folder to browse SQL scripts, search files, or inspect Git status.",
                            ))),
                    )
                    .child(
                        Button::new("workspace-empty-pick")
                            .primary()
                            .small()
                            .icon(LucideIcon::FolderOpen)
                            .label("Attach Directory…")
                            .disabled(self.blocked())
                            .on_click(cx.listener(|this, _, _, cx| this.pick_folder(cx))),
                    ),
            );
        }
        if !self.recent.is_empty() {
            let mut recent_group = GroupBox::new().outline().title("Recent folders");
            for (index, path) in self.recent.iter().enumerate() {
                let target = path.clone();
                recent_group = recent_group.child(
                    Button::new(("workspace-recent", index))
                        .ghost()
                        .small()
                        .icon(LucideIcon::Folder)
                        .label(path.display().to_string())
                        .disabled(self.blocked())
                        .on_click(cx.listener(move |this, _, _, cx| this.load(target.clone(), cx))),
                );
            }
            view = view.child(recent_group);
        }
        view
    }

    fn render_scratches_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let scratches: Vec<String> = list_scratch_files()
            .into_iter()
            .filter(|name| name.to_ascii_lowercase().ends_with(".sql"))
            .collect();
        let mut group = GroupBox::new().outline().title("Scratches and Consoles").child(
            controls().child(
                Button::new("workspace-new-scratch-sql")
                    .secondary()
                    .xsmall()
                    .icon(LucideIcon::Plus)
                    .label("New Scratch SQL")
                    .disabled(self.blocked())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(path) = create_new_scratch_file() {
                            let sql = std::fs::read_to_string(&path)
                                .unwrap_or_else(|_| "-- DB Pro Scratch Console\nSELECT 1;\n".to_owned());
                            this.open_scratch_path(path, sql);
                            cx.notify();
                        }
                    })),
            ),
        );
        if scratches.is_empty() {
            group = group.child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child("No scratch SQL files yet."),
            );
        } else {
            for (idx, name) in scratches.iter().enumerate() {
                group = group.child(self.render_scratch_file_button(idx, name, cx));
            }
        }
        group.into_any_element()
    }

    fn render_scratch_file_button(&self, idx: usize, name: &str, cx: &mut Context<Self>) -> Button {
        let file_name = name.to_owned();
        Button::new(("workspace-scratch-file", idx))
            .ghost()
            .small()
            .icon(LucideIcon::FileCode)
            .label(name.to_owned())
            .disabled(self.blocked())
            .on_click(cx.listener(move |this, _, _, cx| {
                let path = scratches_dir_path().join(&file_name);
                match std::fs::read_to_string(&path) {
                    Ok(sql) => {
                        this.open_scratch_path(path, sql);
                        cx.notify();
                    }
                    Err(err) => {
                        this.error = Some(format!("Could not read {}: {err}", path.display()));
                        cx.notify();
                    }
                }
            }))
    }

    fn render_create_controls(&self, input: &gpui_kit::Entity<InputState>, cx: &mut Context<Self>) -> AnyElement {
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
            )
            .into_any_element()
    }

    fn tree(&self, nodes: &[FileNode], cursor: &mut TreeCursor, cx: &mut Context<Self>) -> Div {
        let mut tree = div().flex().flex_col().gap_0p5();
        for node in nodes {
            let row_index = cursor.index;
            cursor.index += 1;
            let expanded = self.expanded.contains(&node.relative);
            tree = tree.child(self.render_tree_row(node, cursor.depth, row_index, expanded, cx));
            if let Some(children) = node.children.as_ref().filter(|_| expanded) {
                cursor.depth += 1;
                tree = tree.child(self.tree(children, cursor, cx));
                cursor.depth -= 1;
            }
        }
        tree
    }

    fn render_tree_row(
        &self,
        node: &FileNode,
        depth: usize,
        row_index: usize,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_directory = node.children.is_some();
        let target = node.relative.clone();
        let item = self.render_tree_item(node, row_index, expanded, cx);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .pl(px(depth as f32 * 14.))
            .py_0p5()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(div().flex().items_center().min_w(px(0.)).flex_1().child(item))
            .child(
                Button::new(("workspace-delete", row_index))
                    .ghost()
                    .small()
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
            )
            .into_any_element()
    }

    fn render_tree_item(
        &self,
        node: &FileNode,
        row_index: usize,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = node
            .relative
            .file_name()
            .unwrap_or(node.relative.as_os_str())
            .to_string_lossy();
        let path = node.relative.clone();
        if node.children.is_some() {
            let label = format!("{} {name}", if expanded { "▾" } else { "▸" });
            return Button::new(("workspace-folder", row_index))
                .ghost()
                .small()
                .icon(LucideIcon::Folder)
                .label(label)
                .disabled(self.blocked())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.blocked() {
                        if !this.expanded.remove(&path) {
                            this.expanded.insert(path.clone());
                        }
                        cx.notify();
                    }
                }))
                .into_any_element();
        }
        if workspace::is_sql(&path) {
            return Button::new(("workspace-file", row_index))
                .ghost()
                .small()
                .icon(LucideIcon::FileCode)
                .label(name.into_owned())
                .disabled(self.blocked())
                .on_click(cx.listener(move |this, _, _, cx| this.open_sql(path.clone(), cx)))
                .into_any_element();
        }
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .px_2()
            .child(
                Icon::new(LucideIcon::File)
                    .size(px(13.))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(Label::new(name.into_owned()).id(("workspace-file-label", row_index)))
            .into_any_element()
    }

    fn search_view(&self, cx: &mut Context<Self>) -> Div {
        let mut group = GroupBox::new().outline().title("Search files");
        if let Some(input) = &self.search_query {
            group = group.child(
                controls()
                    .child(div().w(px(260.)).child(Input::new(input).disabled(self.blocked())))
                    .child(
                        Button::new("workspace-search-button")
                            .primary()
                            .icon(LucideIcon::Search)
                            .label("Search")
                            .disabled(self.blocked() || input.read(cx).value().trim().is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.find(cx))),
                    ),
            );
        }
        group = self.append_search_results(group, cx);
        column().child(group)
    }

    fn append_search_results(&self, mut group: GroupBox, cx: &mut Context<Self>) -> GroupBox {
        let color = cx.theme().muted_foreground;
        let Some((query, hits)) = &self.search_result else {
            return group.child(Label::new("Search UTF-8 project files up to 1 MiB.").text_color(color));
        };
        if hits.is_empty() {
            return group.child(Label::new(format!("No matches for “{query}”.")).text_color(color));
        }
        let summary = format!(
            "{}{} matches for “{query}”.",
            hits.len(),
            if hits.len() == 200 { "+" } else { "" }
        );
        group = group.child(Label::new(summary).text_color(color));
        for (index, hit) in hits.iter().enumerate() {
            group = group.child(scoped(("search-hit", index), self.render_search_hit(index, hit, cx)));
        }
        group
    }

    fn render_search_hit(&self, index: usize, hit: &SearchHit, cx: &mut Context<Self>) -> AnyElement {
        let label = format!("{}:{}", hit.relative.display(), hit.line);
        let target = hit.relative.clone();
        let lead = if workspace::is_sql(&target) {
            Button::new(("workspace-search-hit", index))
                .ghost()
                .small()
                .label(label)
                .disabled(self.blocked())
                .on_click(cx.listener(move |this, _, _, cx| this.open_sql(target.clone(), cx)))
                .into_any_element()
        } else {
            Label::new(label)
                .id(("workspace-search-result", index))
                .into_any_element()
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .child(lead)
            .child(
                div().font_family("monospace").text_size(tokens::text_caption()).child(
                    Label::new(hit.preview.clone())
                        .id(("workspace-search-preview", index))
                        .text_color(cx.theme().muted_foreground),
                ),
            )
            .into_any_element()
    }

    fn confirmation_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let (Some(confirmation), Some(root)) = (&self.confirmation, self.workspace.as_ref()) else {
            return div().into_any_element();
        };
        let (content, button) = confirmation_content(confirmation, &root.root, cx);
        div()
            .max_h(px(220.))
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().warning)
            .bg(cx.theme().colors.table)
            .overflow_y_scrollbar()
            .child(
                column().child(content).child(
                    controls()
                        .child(button.small().on_click(cx.listener(|this, _, _, cx| this.confirm(cx))))
                        .child(
                            Button::new("workspace-cancel")
                                .secondary()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirmation = None;
                                    cx.notify();
                                })),
                        ),
                ),
            )
            .into_any_element()
    }
}

struct TreeCursor {
    depth: usize,
    index: usize,
}

fn confirmation_content(confirmation: &Confirmation, root: &Path, cx: &Context<FilesPanel>) -> (Div, Button) {
    let color = cx.theme().warning;
    match confirmation {
        Confirmation::Delete { relative, directory } => (
            column()
                .child(Label::new(format!("Delete {}?", visible_path(&root.join(relative)))).text_color(color))
                .when(*directory, |view| {
                    view.child(Label::new("Only empty folders can be deleted.").text_color(color))
                }),
            Button::new("workspace-confirm")
                .danger()
                .small()
                .label("Delete permanently"),
        ),
        Confirmation::Commit { message, status } => {
            let mut view = column()
                .child(
                    Label::new(format!(
                        "Commit staged changes in {} on {}?",
                        visible_path(root),
                        status.branch
                    ))
                    .text_color(color),
                )
                .child(Label::new(format!("Commit message: {message}")));
            for (index, entry) in status.entries.iter().filter(|entry| entry.staged()).enumerate() {
                view = view.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(Tag::info().outline().xsmall().child("Staged"))
                        .child(Label::new(visible_path(&entry.relative)).id(("workspace-commit-path", index))),
                );
            }
            (
                view,
                Button::new("workspace-confirm")
                    .primary()
                    .small()
                    .label("Commit staged changes"),
            )
        }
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
