//! IDE Workspace shell layout: slim 36px Top Bar, 48px Activity Rail, section body, and 26px StatusBar.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    kbd::Kbd,
    label::Label,
    ActiveTheme as _, Icon, Sizable as _, TitleBar,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::i18n::tr;
use super::tokens;
use super::workspace_section::render_section_body;
use super::MigrationShell;

impl MigrationShell {
    pub(super) fn render_query(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(workspace) = self.active_workspace() else {
            return div().into_any_element();
        };
        let mut root = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_0()
            .child(self.render_workspace_top_bar(cx))
            .child(self.render_workspace_body(workspace, cx));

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
        let activity_rail = self.render_activity_rail(workspace.section, cx);
        let disconnecting = self
            .pending_disconnect
            .as_ref()
            .is_some_and(|(_, connection_id)| Some(connection_id.as_str()) == self.active_workspace_id.as_deref());
        let content = if disconnecting {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .child(Label::new("Disconnecting…").text_color(cx.theme().muted_foreground))
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .px_2()
                .py_1p5()
                .child(render_section_body(workspace))
                .into_any_element()
        };

        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h(px(0.))
            .child(activity_rail)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .child(self.render_workspace_feedback(cx))
                    .child(content),
            )
            .into_any_element()
    }

    fn render_workspace_top_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        TitleBar::new()
            .h(px(36.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_1()
                            .min_w(px(0.))
                            .gap_1()
                            .child(div().flex_1().min_w(px(0.)).child(self.render_workspace_tabs(cx)))
                            .child(
                                Button::new("back-to-connections")
                                    .ghost()
                                    .small()
                                    .icon(LucideIcon::Plus)
                                    .label(tr("gpui.connections_title"))
                                    .tooltip(tr("gpui.connections_open_hub"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_connections();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(self.render_topbar_actions(cx)),
            )
            .into_any_element()
    }

    fn render_topbar_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_3()
            .pr_2()
            .child(self.render_command_palette_pill("topbar-command-palette", cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.render_theme_toggle_button("topbar-theme-toggle", cx))
                    .child(self.render_notifications_bell("topbar-notifications-bell", cx)),
            )
            .into_any_element()
    }

    /// Search-field styled launcher for the command palette, shared by the top bar and the hub header.
    pub(super) fn render_command_palette_pill(&self, id: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let shortcut = if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl K" };
        Button::new(id)
            .outline()
            .small()
            .w(px(220.))
            .tooltip("Open Command Palette")
            .child(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .gap_2()
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(LucideIcon::Search).size(px(14.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_left()
                            .text_size(tokens::text_caption())
                            .child("Search or run command…"),
                    )
                    .child(Kbd::label(shortcut)),
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_command_palette(window, cx)))
            .into_any_element()
    }
}
