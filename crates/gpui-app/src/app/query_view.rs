//! Workspace layout: activity rail, main pane, optional files and services panels, status bar.

use gpui_kit::component::{label::Label, ActiveTheme as _};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::tokens;
use super::workspace::ConnectionWorkspace;
use super::workspace_section::{render_section_body, WorkspaceSection};
use super::MigrationShell;

impl MigrationShell {
    pub(super) fn render_query(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(workspace) = self.active_workspace() else {
            return div().into_any_element();
        };
        let main = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .when(self.workspaces.len() > 1, |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .px_2()
                        .pt_1()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(self.render_workspace_tabs(cx)),
                )
            })
            .child(self.render_workspace_body(workspace, cx))
            .when(self.services_open, |this| {
                this.child(self.render_services_island(workspace, cx))
            });

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .bg(cx.theme().background)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_activity_rail(workspace, cx))
                    .child(main),
            )
            .children(
                self.status_bar_snapshot(cx)
                    .map(|snapshot| self.render_status_bar(&snapshot, cx)),
            )
            .into_any_element()
    }

    fn render_workspace_body(&self, workspace: &ConnectionWorkspace, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .child(self.render_main_pane(workspace, cx))
            .when(
                self.workspace_files_open && shows_files_panel(workspace.section),
                |this| {
                    this.child(
                        div()
                            .w(tokens::shell_files_width(cx))
                            .flex_shrink_0()
                            .h_full()
                            .min_h_0()
                            .bg(cx.theme().sidebar)
                            .border_l_1()
                            .border_color(cx.theme().border)
                            .overflow_hidden()
                            .child(workspace.files.clone()),
                    )
                },
            )
            .into_any_element()
    }

    fn render_main_pane(&self, workspace: &ConnectionWorkspace, cx: &mut Context<Self>) -> AnyElement {
        let pane = div().flex().flex_col().flex_1().min_w_0().min_h_0();
        let disconnecting = self
            .pending_disconnect
            .as_ref()
            .is_some_and(|(_, connection_id)| Some(connection_id.as_str()) == self.active_workspace_id.as_deref());
        if disconnecting {
            return pane
                .items_center()
                .justify_center()
                .child(Label::new("Disconnecting…").text_color(cx.theme().muted_foreground))
                .into_any_element();
        }
        let pane = pane.child(self.render_workspace_feedback(cx));
        // The SQL workbench lays out its own sidebar and padding.
        if workspace.section == WorkspaceSection::Query && workspace.mongodb.is_none() {
            return pane.child(render_section_body(workspace)).into_any_element();
        }
        pane.overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .px_2()
                    .py_1p5()
                    .child(render_section_body(workspace)),
            )
            .into_any_element()
    }
}

/// The files panel would duplicate the Files section and crowd Settings.
pub(super) fn shows_files_panel(section: WorkspaceSection) -> bool {
    !matches!(section, WorkspaceSection::Files | WorkspaceSection::Settings)
}
