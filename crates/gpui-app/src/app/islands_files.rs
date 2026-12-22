//! Right Files & Scratches island and slim Welcome status bar.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use super::demo_db::{create_new_scratch_file, list_scratch_files};
use super::islands_shell::{ISLAND_RADIUS, RIGHT_ISLAND_WIDTH};
use super::theme::IslandsPalette;
use super::tokens;
use super::MigrationShell;

impl MigrationShell {
    pub(super) fn render_right_files_island(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w(px(RIGHT_ISLAND_WIDTH))
            .flex_shrink_0()
            .h_full()
            .min_h(px(0.))
            .rounded(px(ISLAND_RADIUS))
            .bg(palette.island_bg)
            .border_1()
            .border_color(palette.island_border)
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(self.render_files_island_header(cx))
            .child(self.render_files_island_tree(palette, cx))
            .into_any_element()
    }

    fn render_files_island_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let shell = cx.entity().downgrade();
        let title = if self.files_scratches_only {
            "Scratches"
        } else {
            "Files"
        };

        div()
            .flex()
            .items_center()
            .px_2()
            .py_1p5()
            .child(
                Button::new("files-island-header-menu")
                    .ghost()
                    .small()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_size(tokens::text_ui())
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .child(title)
                            .child(
                                Icon::new(LucideIcon::ChevronDown)
                                    .size(px(12.))
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .dropdown_menu(move |menu: PopupMenu, _, _| build_files_header_menu(menu, &shell)),
            )
            .into_any_element()
    }

    fn render_files_island_tree(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        let scratches: Vec<String> = list_scratch_files()
            .into_iter()
            .filter(|name| name.to_ascii_lowercase().ends_with(".sql"))
            .collect();
        let mut tree = div()
            .flex_1()
            .overflow_y_scrollbar()
            .px_2()
            .py_1()
            .flex()
            .flex_col()
            .gap_0p5()
            .when(!self.files_scratches_only, |this| {
                this.child(self.render_default_project_row(palette, cx))
            })
            .child(self.render_scratches_root_row(palette, cx));

        if scratches.is_empty() {
            tree = tree.child(
                div()
                    .pl_6()
                    .pr_2p5()
                    .py_1()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child("Click + to create a scratch SQL file"),
            );
        } else {
            for name in scratches.iter().take(12) {
                tree = tree.child(self.render_scratch_file_row(name, palette, cx));
            }
        }
        tree.into_any_element()
    }

    fn render_scratch_file_row(&self, name: &str, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        let file_name = name.to_owned();
        div()
            .id(format!("scratch-file-{name}"))
            .flex()
            .items_center()
            .gap_2()
            .pl_6()
            .pr_2p5()
            .py_1()
            .rounded(px(5.))
            .cursor_pointer()
            .hover(|s| s.bg(palette.button_bg))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_scratch_file_in_editor(&file_name, window, cx);
            }))
            .child(
                Icon::new(LucideIcon::FileText)
                    .size(px(13.))
                    .text_color(cx.theme().blue),
            )
            .child(
                div()
                    .truncate()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().foreground)
                    .child(name.to_owned()),
            )
            .into_any_element()
    }

    fn render_scratches_root_row(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("files-scratches")
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2p5()
            .py_1p5()
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(palette.button_bg))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(path) = create_new_scratch_file() {
                    this.feedback
                        .notify_success("Scratch created", path.display().to_string());
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Icon::new(LucideIcon::FileCode)
                            .size(px(14.))
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .text_size(tokens::text_ui())
                            .text_color(cx.theme().foreground)
                            .child("Scratches and Consoles"),
                    ),
            )
            .child(
                Icon::new(LucideIcon::Plus)
                    .size(px(12.))
                    .text_color(cx.theme().muted_foreground),
            )
            .into_any_element()
    }

    pub(super) fn render_welcome_status_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .h_7()
            .w_full()
            .flex_shrink_0()
            .bg(cx.theme().sidebar)
            .border_t_1()
            .border_color(cx.theme().border)
            .px_4()
            .flex()
            .items_center()
            .justify_between()
            .text_size(tokens::welcome_caption())
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(div().size_1p5().rounded_full().bg(cx.theme().border))
                            .child("Disconnected"),
                    )
                    .child("No active connection"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child("Welcome")
                    .child("UTF-8")
                    .child(self.render_notifications_bell("welcome-status-bell", cx)),
            )
            .into_any_element()
    }

    fn render_default_project_row(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        let (folder_name, path_label) = match &self.attached_project_dir {
            Some(dir) => (
                dir.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("workspace")
                    .to_owned(),
                dir.display().to_string(),
            ),
            None => ("default".to_owned(), "~/DBProProjects/default".to_owned()),
        };
        div()
            .id("files-default-root")
            .flex()
            .items_center()
            .gap_2()
            .px_2p5()
            .py_1p5()
            .rounded(px(6.))
            .bg(palette.tree_selected_bg)
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.attach_welcome_directory(cx)))
            .child(
                Icon::new(LucideIcon::Folder)
                    .size(px(14.))
                    .text_color(cx.theme().foreground),
            )
            .child(
                div()
                    .text_size(tokens::text_ui())
                    .font_medium()
                    .text_color(cx.theme().foreground)
                    .child(folder_name),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(path_label),
            )
            .into_any_element()
    }
}

fn build_files_header_menu(mut menu: PopupMenu, shell: &gpui_kit::WeakEntity<MigrationShell>) -> PopupMenu {
    let s1 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Project Files & Scratches")
            .icon(LucideIcon::Folder)
            .on_click(move |_, _, cx| {
                let _ = s1.update(cx, |this, cx| {
                    this.files_scratches_only = false;
                    cx.notify();
                });
            }),
    );
    let s2 = shell.clone();
    menu = menu.item(
        PopupMenuItem::new("Scratches and Consoles Only")
            .icon(LucideIcon::FileCode)
            .on_click(move |_, _, cx| {
                let _ = s2.update(cx, |this, cx| {
                    this.files_scratches_only = true;
                    cx.notify();
                });
            }),
    );
    let s_attach = shell.clone();
    menu = menu.separator().item(
        PopupMenuItem::new("Attach Directory…")
            .icon(LucideIcon::FolderOpen)
            .on_click(move |_, _, cx| {
                let _ = s_attach.update(cx, |this, cx| this.attach_welcome_directory(cx));
            }),
    );
    let s3 = shell.clone();
    menu.item(
        PopupMenuItem::new("New Scratch SQL File")
            .icon(LucideIcon::Plus)
            .on_click(move |_, _, cx| {
                let _ = s3.update(cx, |this, cx| {
                    if let Some(path) = create_new_scratch_file() {
                        this.feedback
                            .notify_success("Scratch created", path.display().to_string());
                        cx.notify();
                    }
                });
            }),
    )
}
