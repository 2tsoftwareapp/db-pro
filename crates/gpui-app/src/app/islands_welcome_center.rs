//! Center welcome island: primary hero buttons, Quick Tour card, and utility footer bar.

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use super::islands_modals::WelcomeModal;
use super::islands_shell::ISLAND_RADIUS;
use super::preferences::apply_theme_preference;
use super::theme::IslandsPalette;
use super::tokens;
use super::MigrationShell;

impl MigrationShell {
    pub(super) fn render_center_welcome_island(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .min_h(px(0.))
            .rounded(px(ISLAND_RADIUS))
            .bg(palette.island_bg)
            .border_1()
            .border_color(palette.island_border)
            .flex()
            .flex_col()
            .justify_between()
            .child(div().h(px(24.)))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_8()
                    .px_6()
                    .child(self.render_welcome_primary_buttons(palette, cx))
                    .when(self.show_quick_tour, |this| {
                        this.child(self.render_quick_tour_card(palette, cx))
                    }),
            )
            .child(self.render_welcome_bottom_links(palette, cx))
            .into_any_element()
    }

    fn render_welcome_primary_buttons(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap_3()
            .child(render_hero_button(
                "welcome-new-agent-session",
                LucideIcon::Sparkles,
                "New Agent Session",
                true,
                palette,
                cx.listener(|this, _, window, cx| this.launch_agent_session(window, cx)),
                cx,
            ))
            .child(render_hero_button(
                "welcome-new-data-source",
                LucideIcon::Database,
                "New Data Source",
                false,
                palette,
                cx.listener(|this, _, window, cx| this.open_new_connection(window, cx)),
                cx,
            ))
            .child(render_hero_button(
                "welcome-online-help",
                LucideIcon::FileText,
                "Online Help",
                false,
                palette,
                cx.listener(|this, _, _, cx| {
                    this.welcome_modal = Some(WelcomeModal::Help);
                    cx.notify();
                }),
                cx,
            ))
            .into_any_element()
    }

    fn render_quick_tour_card(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .relative()
            .w(px(368.))
            .rounded(px(ISLAND_RADIUS))
            .bg(palette.tour_bg)
            .border_1()
            .border_color(palette.tour_border)
            .p_5()
            .overflow_hidden()
            .child(render_tour_decorative_motif(palette))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(self.render_tour_card_header(palette, cx))
                    .child(
                        div()
                            .max_w(px(280.))
                            .text_size(tokens::text_ui())
                            .text_color(palette.tour_body)
                            .child("Learn how to browse database objects, run queries, and work with query results"),
                    )
                    .child(self.render_tour_start_button(palette, cx)),
            )
            .into_any_element()
    }

    fn render_tour_card_header(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(tokens::text_panel_title())
                    .font_semibold()
                    .text_color(palette.tour_title)
                    .child("Take a Quick Tour"),
            )
            .child(
                Button::new("welcome-dismiss-tour")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(LucideIcon::X).text_color(palette.tour_body))
                    .tooltip("Dismiss")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_quick_tour = false;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_tour_start_button(&self, _palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .pt_1()
            .child(
                Button::new("welcome-start-tour")
                    .outline()
                    .small()
                    .label("Start Tour")
                    .on_click(cx.listener(|this, _, _, cx| this.launch_demo_sqlite(cx))),
            )
            .into_any_element()
    }

    fn render_welcome_bottom_links(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .pb_4()
            .px_4()
            .child(self.render_footer_links_row(palette, cx))
            .child(self.render_footer_privacy_note(cx))
            .into_any_element()
    }

    fn render_footer_links_row(&self, palette: IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_center()
            .gap_5()
            .child(render_footer_link(
                "footer-plugins",
                LucideIcon::Plug,
                "Plugins",
                palette,
                cx.listener(|this, _, _, cx| {
                    this.welcome_modal = Some(WelcomeModal::Plugins);
                    cx.notify();
                }),
                cx,
            ))
            .child(self.render_footer_theme_dropdown(cx))
            .child(self.render_footer_keymap_dropdown(cx))
            .child(render_footer_link(
                "footer-docs",
                LucideIcon::Compass,
                "DB Pro Docs",
                palette,
                cx.listener(|this, _, _, cx| {
                    this.welcome_modal = Some(WelcomeModal::Help);
                    cx.notify();
                }),
                cx,
            ))
            .into_any_element()
    }

    fn render_footer_privacy_note(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_center()
            .gap_1p5()
            .text_size(tokens::text_caption())
            .text_color(cx.theme().muted_foreground)
            .child("Local-first & private. Error reports are off by default.")
            .child(
                div()
                    .id("footer-configure-telemetry")
                    .cursor_pointer()
                    .text_color(cx.theme().link)
                    .child("Configure…")
                    .on_click(cx.listener(|this, _, _, cx| this.open_settings_section("data_sharing", false, cx))),
            )
            .into_any_element()
    }

    fn render_footer_theme_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_dark = cx.theme().is_dark();
        let label = if is_dark {
            "Theme: Islands Dark"
        } else {
            "Theme: Islands Light"
        };
        let icon = if is_dark { LucideIcon::Moon } else { LucideIcon::Sun };
        let shell = cx.entity().downgrade();

        Button::new("footer-theme")
            .ghost()
            .xsmall()
            .child(render_footer_dropdown_label(icon, label, cx))
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                let modes: [(&str, &str, LucideIcon); 3] = [
                    ("Islands Dark", "dark", LucideIcon::Moon),
                    ("Islands Light", "light", LucideIcon::Sun),
                    ("Sync with System", "system", LucideIcon::SunMoon),
                ];
                for (title, key, icon) in modes {
                    let s = shell.clone();
                    menu = menu.item(PopupMenuItem::new(title).icon(icon).on_click(move |_, window, cx| {
                        apply_theme_preference(key, Some(window), cx);
                        let _ = s.update(cx, |_, cx| cx.notify());
                    }));
                }
                menu
            })
            .into_any_element()
    }

    fn render_footer_keymap_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let label = if cfg!(target_os = "macos") {
            "Keymap: DB Pro (macOS)"
        } else {
            "Keymap: DB Pro"
        };
        let shell = cx.entity().downgrade();

        Button::new("footer-keymap")
            .ghost()
            .xsmall()
            .child(render_footer_dropdown_label(LucideIcon::Command, label, cx))
            .dropdown_menu(move |mut menu: PopupMenu, _, _| {
                let s1 = shell.clone();
                menu = menu.item(
                    PopupMenuItem::new("Keyboard Shortcuts Reference…")
                        .icon(LucideIcon::Command)
                        .on_click(move |_, _, cx| {
                            let _ = s1.update(cx, |this, cx| {
                                this.welcome_modal = Some(WelcomeModal::Help);
                                cx.notify();
                            });
                        }),
                );
                let s2 = shell.clone();
                menu = menu.item(
                    PopupMenuItem::new("Customize Keybindings in Settings…")
                        .icon(LucideIcon::Settings)
                        .on_click(move |_, _, cx| {
                            let _ = s2.update(cx, |this, cx| {
                                this.open_settings_section("keybindings", false, cx);
                            });
                        }),
                );
                menu
            })
            .into_any_element()
    }
}

fn render_hero_button(
    id: &'static str,
    icon: LucideIcon,
    label: &'static str,
    focused: bool,
    palette: IslandsPalette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    _cx: &Context<MigrationShell>,
) -> AnyElement {
    Button::new(id)
        .secondary()
        .h(px(40.))
        .px_4()
        .icon(icon)
        .label(label)
        .when(focused, |btn| btn.border_2().border_color(palette.focus_ring))
        .on_click(on_click)
        .into_any_element()
}

fn render_tour_decorative_motif(palette: IslandsPalette) -> AnyElement {
    div()
        .absolute()
        .right(px(14.))
        .bottom(px(12.))
        .flex()
        .items_end()
        .gap_2()
        .child(
            Icon::new(LucideIcon::Database)
                .size(px(28.))
                .text_color(palette.tour_art_tint),
        )
        .child(
            Icon::new(LucideIcon::Table)
                .size(px(34.))
                .text_color(palette.tour_art_tint),
        )
        .into_any_element()
}

fn render_footer_link(
    id: &'static str,
    icon: LucideIcon,
    label: &'static str,
    _palette: IslandsPalette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    _cx: &Context<MigrationShell>,
) -> AnyElement {
    Button::new(id)
        .ghost()
        .xsmall()
        .icon(icon)
        .label(label)
        .on_click(on_click)
        .into_any_element()
}

fn render_footer_dropdown_label(icon: LucideIcon, label: &'static str, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(Icon::new(icon).size(px(13.)).text_color(cx.theme().muted_foreground))
        .child(
            div()
                .text_size(tokens::text_caption())
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(
            Icon::new(LucideIcon::ChevronDown)
                .size(px(11.))
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}
