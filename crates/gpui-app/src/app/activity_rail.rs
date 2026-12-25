//! Vertical activity rail: one icon per workspace surface.

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Icon,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, AnyElement, Context, Hsla, IntoElement as _, ParentElement as _, Styled as _};

use super::activity_rail_model::{rail_layout, RailItem, RailState, RailTarget};
use super::i18n::tr;
use super::islands_welcome_center::shortcut_label;
use super::tokens;
use super::workspace::ConnectionWorkspace;
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;

impl MigrationShell {
    pub(super) fn render_activity_rail(&self, workspace: &ConnectionWorkspace, cx: &mut Context<Self>) -> AnyElement {
        let layout = rail_layout(RailState {
            section: workspace.section,
            surface: workspace.query.read(cx).surface(),
            is_mongodb: workspace.mongodb.is_some(),
        });
        let mut scrolling = rail_column();
        for (index, group) in layout.groups.into_iter().enumerate() {
            if index > 0 {
                scrolling = scrolling.child(div().w_5().h_px().flex_shrink_0().bg(cx.theme().border));
            }
            scrolling = scrolling.children(group.into_iter().map(|item| self.render_rail_item(item, cx)));
        }
        let pinned = rail_column()
            .flex_shrink_0()
            .pt_2()
            .children(layout.pinned.into_iter().map(|item| self.render_rail_item(item, cx)));

        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(tokens::shell_rail_width(cx))
            .h_full()
            .min_h_0()
            .py_2()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scrollbar()
                    .child(scrolling),
            )
            .child(pinned)
            .into_any_element()
    }

    fn render_rail_item(&self, item: RailItem, cx: &mut Context<Self>) -> AnyElement {
        let busy = item.target == RailTarget::Section(WorkspaceSection::Tasks)
            && self.saved_tasks.read(cx).has_running_tasks();
        let accent = cx.theme().info;
        let target = item.target;

        div()
            .relative()
            .flex_shrink_0()
            .child(
                Button::new(item.label_key)
                    .ghost()
                    .size(tokens::shell_control(cx))
                    .p_0()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(cx.theme().transparent)
                    .when(item.active, |button| {
                        button.bg(accent.opacity(0.15)).border_color(accent.opacity(0.3))
                    })
                    .child(
                        Icon::new(item.icon)
                            .size(tokens::shell_rail_icon(cx))
                            .text_color(self.rail_icon_color(item, cx)),
                    )
                    .disabled(!item.enabled)
                    .accessibility_label(tr(item.label_key))
                    .tooltip(rail_tooltip(item, cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_rail_target(target, cx))),
            )
            .when(busy, |this| {
                this.child(
                    div()
                        .absolute()
                        .top_1()
                        .right_1()
                        .size_1p5()
                        .rounded_full()
                        .bg(cx.theme().primary),
                )
            })
            .into_any_element()
    }

    fn rail_icon_color(&self, item: RailItem, cx: &Context<Self>) -> Hsla {
        let theme = cx.theme();
        if !item.enabled {
            return theme.muted_foreground.opacity(0.4);
        }
        if item.active {
            return theme.info;
        }
        match item.target {
            RailTarget::SchemaDiagram => theme.magenta,
            RailTarget::Section(WorkspaceSection::Settings) => theme.cyan,
            _ => theme.muted_foreground,
        }
    }

    fn open_rail_target(&mut self, target: RailTarget, cx: &mut Context<Self>) {
        match target {
            RailTarget::Explorer => self.toggle_explorer(cx),
            RailTarget::Section(section) => {
                let was_active = self.active_workspace().is_some_and(|ws| ws.section == section);
                self.show_section(section, cx);
                // A second click on Query leaves the drawer or diagram for the editor.
                if section == WorkspaceSection::Query && was_active {
                    self.update_active_query(cx, |query, cx| query.show_editor(cx));
                }
            }
            RailTarget::Library(panel) => {
                let on_query = self.show_query_section(cx);
                self.update_active_query(cx, |query, cx| query.toggle_library_panel(panel, on_query, cx));
            }
            RailTarget::SchemaDiagram => {
                let on_query = self.show_query_section(cx);
                self.update_active_query(cx, |query, cx| query.toggle_schema_diagram(on_query, cx));
            }
        }
    }

    /// Switches to the Query section; returns whether it was already showing.
    fn show_query_section(&mut self, cx: &mut Context<Self>) -> bool {
        let already_there = self
            .active_workspace()
            .is_some_and(|ws| ws.section == WorkspaceSection::Query);
        if !already_there {
            self.show_section(WorkspaceSection::Query, cx);
        }
        already_there
    }

    /// Toggles the explorer, or brings it into view from another section.
    pub(super) fn toggle_explorer(&mut self, cx: &mut Context<Self>) {
        let on_query = self.show_query_section(cx);
        let collapsed = self
            .active_workspace()
            .is_some_and(|ws| ws.query.read(cx).is_sidebar_collapsed());
        if on_query || collapsed {
            self.toggle_active_sidebar(cx);
        }
    }

    fn update_active_query(
        &mut self,
        cx: &mut Context<Self>,
        update: impl FnOnce(
            &mut crate::query_workbench::QueryWorkbench,
            &mut Context<crate::query_workbench::QueryWorkbench>,
        ),
    ) {
        if let Some(query) = self.active_workspace().map(|ws| ws.query.clone()) {
            query.update(cx, update);
            cx.notify();
        }
    }
}

fn rail_column() -> gpui_kit::Div {
    div().flex().flex_col().items_center().gap_1p5().w_full()
}

/// Label with its real shortcut, or the reason why the entry is disabled.
fn rail_tooltip(item: RailItem, cx: &Context<MigrationShell>) -> String {
    let label = tr(item.label_key);
    if !item.enabled {
        return format!("{label}: {}", tr("gpui.rail_unavailable_mongodb"));
    }
    match item.command_id {
        Some(id) => format!("{label} ({})", shortcut_label(id, cx)),
        None => label,
    }
}
