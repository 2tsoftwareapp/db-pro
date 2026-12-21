//! IDE Workspace shell layout: floating Islands container with main workbench,
//! toggleable Right Files island, and 26px StatusBar.

use gpui_kit::component::{label::Label, ActiveTheme as _};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::theme::islands_palette;
use super::workspace_section::{render_section_body, WorkspaceSection};
use super::MigrationShell;

const WORKSPACE_FILES_ISLAND_WIDTH: f32 = 296.0;

impl MigrationShell {
    pub(super) fn render_query(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(workspace) = self.active_workspace() else {
            return div().into_any_element();
        };
        let palette = islands_palette(cx.theme());
        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_0()
            .bg(palette.shell_bg);

        if self.workspaces.len() > 1 {
            root = root.child(
                div()
                    .px(px(6.))
                    .pb(px(4.))
                    .flex()
                    .items_center()
                    .child(self.render_workspace_tabs(cx)),
            );
        }

        let islands_area = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .px(px(6.))
            .pb(px(4.))
            .gap(px(6.))
            .child(self.render_workspace_body(workspace, cx))
            .when(self.services_open, |this| {
                this.child(self.render_services_island(workspace, cx))
            });

        root = root.child(islands_area);

        if let Some(snapshot) = self.status_bar_snapshot(cx) {
            root = root.child(self.render_status_bar(&snapshot, cx));
        }
        root.into_any_element()
    }

    fn render_workspace_body(
        &self,
        workspace: &super::workspace::ConnectionWorkspace,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let show_right_files = self.workspace_files_open
            && self.hub_settings.is_none()
            && !matches!(workspace.section, WorkspaceSection::Files | WorkspaceSection::Settings);

        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h(px(0.))
            .gap(px(6.))
            .child(self.render_main_pane(workspace, palette, cx))
            .when(show_right_files, |this| {
                this.child(
                    div()
                        .w(px(WORKSPACE_FILES_ISLAND_WIDTH))
                        .flex_shrink_0()
                        .h_full()
                        .min_h(px(0.))
                        .rounded(px(10.))
                        .bg(palette.island_bg)
                        .border_1()
                        .border_color(palette.island_border)
                        .overflow_hidden()
                        .child(workspace.files.clone()),
                )
            })
            .into_any_element()
    }

    fn render_main_pane(
        &self,
        workspace: &super::workspace::ConnectionWorkspace,
        palette: super::theme::IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let disconnecting = self
            .pending_disconnect
            .as_ref()
            .is_some_and(|(_, connection_id)| Some(connection_id.as_str()) == self.active_workspace_id.as_deref());
        if disconnecting {
            return div()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .rounded(px(10.))
                .bg(palette.island_bg)
                .border_1()
                .border_color(palette.island_border)
                .flex()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .child(Label::new("Disconnecting…").text_color(cx.theme().muted_foreground))
                .into_any_element();
        }
        if workspace.section == WorkspaceSection::Query && workspace.mongodb.is_none() {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .child(self.render_workspace_feedback(cx))
                .child(render_section_body(workspace))
                .into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .rounded(px(10.))
            .bg(palette.island_bg)
            .border_1()
            .border_color(palette.island_border)
            .overflow_hidden()
            .child(self.render_workspace_feedback(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .px_2()
                    .py_1p5()
                    .child(render_section_body(workspace)),
            )
            .into_any_element()
    }
}
