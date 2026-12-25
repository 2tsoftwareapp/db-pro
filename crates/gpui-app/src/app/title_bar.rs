//! Title bar shared by the welcome screen and the workspaces: app menu, connection,
//! global search, theme switch and "Ask AI".

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu},
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, TitleBar,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::i18n::tr;
use super::islands_shell::{build_workspace_switcher_menu, WorkspaceSwitcherContext};
use super::islands_welcome_center::{keycap, render_icon_tile, shortcut_label};
use super::theme::{driver_accent_color, surface_lowest};
use super::tokens;
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;

impl MigrationShell {
    pub(super) fn render_title_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        TitleBar::new()
            .h(tokens::shell_title_bar_height(cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_1()
                    .h_full()
                    .min_w_0()
                    .pr_4()
                    .gap_3()
                    .text_size(tokens::shell_text(cx))
                    .child(self.render_title_bar_start(cx))
                    .child(self.render_global_search(cx))
                    .child(self.render_title_bar_end(cx)),
            )
            .into_any_element()
    }

    fn render_title_bar_start(&self, cx: &mut Context<Self>) -> AnyElement {
        let in_settings = self.hub_settings.is_some();
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap_2()
            .when(!in_settings, |this| this.child(self.render_sidebar_toggle(cx)))
            .child(self.render_app_menu(cx))
            .child(div().text_color(cx.theme().muted_foreground).child("/"))
            // The dropdown wraps its trigger, so the chip can only shrink inside this box.
            .child(div().min_w_0().child(self.render_connection_chip(cx)))
            .when(in_settings, |this| {
                this.child(
                    Button::new("title-bar-settings-back")
                        .ghost()
                        .small()
                        .icon(LucideIcon::ArrowLeft)
                        .label("Back")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.hub_settings = None;
                            cx.notify();
                        })),
                )
            })
            .into_any_element()
    }

    fn render_sidebar_toggle(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("title-bar-toggle-sidebar")
            .ghost()
            .small()
            .flex_shrink_0()
            .icon(LucideIcon::PanelLeft)
            .tooltip(format!(
                "{} ({})",
                tr("gpui.toggle_sidebar"),
                shortcut_label("view.toggle_sidebar", cx)
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.active_workspace().is_some() {
                    this.toggle_explorer(cx);
                } else {
                    this.left_island_open = !this.left_island_open;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    /// Product mark; its menu holds settings, themes, keymap, help and updates.
    fn render_app_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let build_menu = self.settings_entry_menu(cx);
        Button::new("title-bar-app-menu")
            .ghost()
            .h(tokens::shell_control(cx))
            .px_1()
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(render_icon_tile(LucideIcon::Database, cx.theme().info, cx))
                    .child(
                        div()
                            .text_size(tokens::shell_title_text(cx))
                            .font_semibold()
                            .child("DB Pro"),
                    ),
            )
            .dropdown_menu(build_menu)
            .into_any_element()
    }

    fn render_connection_chip(&self, cx: &mut Context<Self>) -> AnyElement {
        let switcher = self.workspace_switcher_context(cx);
        let connection = self.active_workspace().map(|ws| {
            let query = ws.query.read(cx);
            let dot = if query.session_lost_label().is_some() {
                cx.theme().danger
            } else if query.holds_transaction() {
                cx.theme().warning
            } else {
                cx.theme().success
            };
            (ws.connection.name.clone(), ws.connection.driver.clone(), dot)
        });
        let theme = cx.theme();
        let dot = connection.as_ref().map_or(theme.border, |(_, _, dot)| *dot);
        let label = div()
            .flex()
            .items_center()
            .min_w_0()
            .gap_1p5()
            .text_size(tokens::shell_caption(cx))
            .child(div().size_1p5().flex_shrink_0().rounded_full().bg(dot))
            .map(|row| match connection {
                Some((name, driver, _)) => row
                    .child(div().min_w_0().truncate().font_medium().child(name))
                    .child(render_driver_tag(driver, cx)),
                None => row.child(div().text_color(theme.muted_foreground).child(tr("gpui.no_connection"))),
            })
            .child(
                Icon::new(LucideIcon::ChevronDown)
                    .xsmall()
                    .text_color(theme.muted_foreground),
            );
        Button::new("title-bar-connection")
            .outline()
            .h_6()
            .min_w_0()
            .max_w(tokens::shell_connection_max_width(cx))
            .px_2()
            .rounded(theme.radius)
            .bg(theme.secondary)
            .child(label)
            .tooltip(tr("gpui.connections_open_hub"))
            .dropdown_menu(move |menu: PopupMenu, _, _| build_workspace_switcher_menu(menu, &switcher))
            .into_any_element()
    }

    fn workspace_switcher_context(&self, cx: &Context<Self>) -> WorkspaceSwitcherContext {
        WorkspaceSwitcherContext {
            open_workspaces: self
                .workspaces
                .iter()
                .map(|ws| {
                    (
                        ws.connection.id.clone(),
                        ws.connection.name.clone(),
                        ws.connection.driver.clone(),
                    )
                })
                .collect(),
            connections: self.connections.clone().unwrap_or_default(),
            active_id: self.active_workspace_id.clone(),
            shell: cx.entity().downgrade(),
        }
    }

    fn render_global_search(&self, cx: &mut Context<Self>) -> AnyElement {
        let placeholder = if self.active_workspace().is_some() {
            tr("gpui.search_workspace")
        } else {
            tr("gpui.search_welcome")
        };
        Button::new("title-bar-search")
            .outline()
            .w(tokens::shell_search_width(cx))
            .h(tokens::shell_control(cx))
            .min_w_0()
            .px_2()
            .rounded(cx.theme().radius)
            .bg(surface_lowest(cx.theme()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .text_size(tokens::shell_text(cx))
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(LucideIcon::Search).small().text_color(cx.theme().info))
                    .child(div().flex_1().min_w_0().truncate().child(placeholder))
                    .child(keycap(shortcut_label("palette.quick_open", cx), cx)),
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_command_palette(window, cx)))
            .into_any_element()
    }

    fn render_title_bar_end(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme_icon = if cx.theme().is_dark() {
            Icon::new(LucideIcon::Sun).text_color(cx.theme().warning)
        } else {
            Icon::new(LucideIcon::Moon).text_color(cx.theme().warning)
        };
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .child(
                Button::new("title-bar-theme")
                    .outline()
                    .size(tokens::shell_control(cx))
                    .p_0()
                    .rounded(cx.theme().radius_lg)
                    .bg(cx.theme().secondary)
                    .child(theme_icon.small())
                    .tooltip(tr("gpui.toggle_theme"))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_theme(window, cx))),
            )
            .child(self.render_ask_ai(cx))
            .into_any_element()
    }

    fn render_ask_ai(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.hub_settings.is_none()
            && self
                .active_workspace()
                .is_some_and(|ws| ws.section == WorkspaceSection::Agent);
        // MongoDB connections have no agent, so the button would only lead to a notice.
        let supported = self.active_workspace().is_none_or(|ws| ws.mongodb.is_none());
        let accent = if supported {
            cx.theme().magenta
        } else {
            cx.theme().muted_foreground.opacity(0.4)
        };
        let label = tr("gpui.ask_ai");
        let tooltip = if supported {
            format!("{label} ({})", shortcut_label("section.agent", cx))
        } else {
            format!("{label}: {}", tr("gpui.rail_unavailable_mongodb"))
        };
        Button::new("title-bar-ask-ai")
            .outline()
            .h(tokens::shell_control(cx))
            .px_3()
            .flex_shrink_0()
            .rounded(cx.theme().radius_lg)
            .bg(accent.opacity(if open { 0.3 } else { 0.15 }))
            .border_color(accent.opacity(if open { 0.6 } else { 0.3 }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .text_size(tokens::shell_caption(cx))
                    .font_medium()
                    .text_color(accent)
                    .child(Icon::new(LucideIcon::Sparkles).xsmall().text_color(accent))
                    .child(label),
            )
            .disabled(!supported)
            .tooltip(tooltip)
            .on_click(cx.listener(|this, _, window, cx| this.launch_agent_session(window, cx)))
            .into_any_element()
    }
}

fn render_driver_tag(driver: String, cx: &gpui_kit::App) -> AnyElement {
    let theme = cx.theme();
    let accent = driver_accent_color(&driver, theme);
    div()
        .flex_shrink_0()
        .px_1()
        .rounded(tokens::radius_xs())
        .bg(accent.opacity(0.15))
        .font_family(theme.mono_font_family.clone())
        .text_color(accent)
        .child(driver)
        .into_any_element()
}
