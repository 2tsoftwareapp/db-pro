use crate::app::theme::islands_palette;
use crate::app::tokens;
use crate::ui::keyed_label;
use db_pro_core::domain::history::Settings;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window,
};

use super::{
    filter_plugins, nav_matches, BundledPlugin, PluginsTab, SettingsEvent, SettingsPanel, SettingsSection,
    BUNDLED_PLUGINS, MAX_FONT_SIZE, MAX_PAGE_SIZE, MAX_TAB_WIDTH, MIN_FONT_SIZE, MIN_PAGE_SIZE, MIN_TAB_WIDTH,
};
use crate::app::i18n::{tr, UiLanguage};

impl Render for SettingsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);
        let palette = islands_palette(cx.theme());

        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .overflow_hidden()
            .child(self.render_header(cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_hidden()
                    .child(self.render_section_nav(cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .h_full()
                            .min_h(px(0.))
                            .overflow_hidden()
                            .child(self.render_breadcrumb_bar(cx))
                            .child(self.render_feedback(cx))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .min_h(px(0.))
                                    .overflow_y_scrollbar()
                                    .px_5()
                                    .py_3()
                                    .child(self.render_body(cx)),
                            ),
                    ),
            )
            .child(self.render_footer(palette, cx))
    }
}

impl SettingsPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(38.))
            .flex_shrink_0()
            .px_4()
            .bg(palette.shell_bg)
            .border_b_1()
            .border_color(palette.island_border)
            .child(
                div()
                    .text_size(tokens::text_ui())
                    .font_semibold()
                    .text_color(cx.theme().foreground)
                    .child(Label::new(tr("app.settings"))),
            )
            .child(
                Button::new("settings-close-x")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::X)
                    .tooltip("Close Settings")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.reset_pending_inputs(window, cx);
                        cx.emit(SettingsEvent::Close);
                    })),
            )
            .into_any_element()
    }

    fn render_breadcrumb_bar(&self, cx: &Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let (category, subpage) = self.section.breadcrumb();
        let mut bar = div()
            .flex()
            .items_center()
            .gap_1p5()
            .h(px(36.))
            .flex_shrink_0()
            .px_5()
            .border_b_1()
            .border_color(palette.island_border)
            .text_size(tokens::text_ui())
            .font_semibold()
            .text_color(cx.theme().foreground)
            .child(Label::new(category));

        if let Some(sub) = subpage {
            bar = bar
                .child(
                    Icon::new(LucideIcon::ChevronRight)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(Label::new(sub));
        }
        bar.into_any_element()
    }

    fn render_section_nav(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let query = self
            .nav_search_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default();

        let search_box = self
            .nav_search_input
            .as_ref()
            .map(|input| Input::new(input).small().into_any_element())
            .unwrap_or_else(|| div().into_any_element());

        let mut tree = div().flex().flex_col().gap_0p5().p_2();
        tree = self.append_appearance_group(&query, tree, cx);
        tree = self.append_database_group(&query, tree, cx);
        tree = self.append_leaf_nav(&query, tree, cx);

        div()
            .flex()
            .flex_col()
            .w(px(240.))
            .flex_shrink_0()
            .h_full()
            .min_h(px(0.))
            .bg(palette.shell_bg)
            .border_r_1()
            .border_color(palette.island_border)
            .overflow_hidden()
            .child(
                div()
                    .p_2()
                    .border_b_1()
                    .border_color(palette.island_border)
                    .child(search_box),
            )
            .child(div().flex_1().min_h(px(0.)).overflow_y_scrollbar().child(tree))
            .into_any_element()
    }

    fn append_appearance_group(&self, query: &str, mut tree: gpui_kit::Div, cx: &mut Context<Self>) -> gpui_kit::Div {
        let show_app = nav_matches(query, "Appearance", "theme dark light system motion zoom");
        let show_share = nav_matches(query, "Data Sharing", "privacy telemetry local");
        let group_hit = nav_matches(query, "Appearance & Behavior", "appearance behavior");
        if !show_app && !show_share && !group_hit {
            return tree;
        }
        let expanded = self.appearance_group_expanded || !query.trim().is_empty();
        tree = tree.child(self.render_tree_group_header(
            "settings-group-appearance",
            tr("gpui.section_appearance_behavior"),
            expanded,
            cx.listener(|this, _, _, cx| {
                this.appearance_group_expanded = !this.appearance_group_expanded;
                cx.notify();
            }),
            cx,
        ));
        if expanded {
            if show_app || group_hit {
                tree = tree.child(self.render_tree_item(SettingsSection::Appearance, true, cx));
            }
            if show_share || group_hit {
                tree = tree.child(self.render_tree_item(SettingsSection::DataSharing, true, cx));
            }
        }
        tree
    }

    fn append_database_group(&self, query: &str, mut tree: gpui_kit::Div, cx: &mut Context<Self>) -> gpui_kit::Div {
        let show_db = nav_matches(query, "Database General", "startup tabs destructive query connection");
        if !show_db {
            return tree;
        }
        let expanded = self.database_group_expanded || !query.trim().is_empty();
        tree = tree.child(self.render_tree_group_header(
            "settings-group-database",
            tr("gpui.section_database"),
            expanded,
            cx.listener(|this, _, _, cx| {
                this.database_group_expanded = !this.database_group_expanded;
                cx.notify();
            }),
            cx,
        ));
        if expanded {
            let active = matches!(self.section, SettingsSection::General | SettingsSection::Database);
            tree = tree.child(self.render_nav_button(
                "settings-nav-database-general",
                tr("settings.section_general"),
                SettingsSection::Database.icon(),
                active,
                true,
                cx.listener(|this, _, _, cx| {
                    this.section = SettingsSection::Database;
                    cx.notify();
                }),
            ));
        }
        tree
    }

    fn append_leaf_nav(&self, query: &str, mut tree: gpui_kit::Div, cx: &mut Context<Self>) -> gpui_kit::Div {
        let leaves = [
            (SettingsSection::Editor, "font size tab width sql"),
            (SettingsSection::DataGrid, "page size rows grid"),
            (SettingsSection::Keybindings, "keymap shortcuts bindings"),
            (SettingsSection::Plugins, "plugins drivers native rust marketplace"),
            (SettingsSection::Language, "language locale english"),
        ];
        for (section, keywords) in leaves {
            let label = match section {
                SettingsSection::Keybindings => "Keymap".to_owned(),
                _ => section.label(),
            };
            if nav_matches(query, &label, keywords) {
                tree = tree.child(self.render_nav_button(
                    format!("settings-nav-{section:?}"),
                    label,
                    section.icon(),
                    self.section == section,
                    false,
                    cx.listener(move |this, _, _, cx| {
                        this.section = section;
                        cx.notify();
                    }),
                ));
            }
        }
        tree
    }

    fn render_tree_group_header(
        &self,
        id: &'static str,
        label: String,
        expanded: bool,
        on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
        cx: &Context<Self>,
    ) -> AnyElement {
        let chevron = if expanded {
            LucideIcon::ChevronDown
        } else {
            LucideIcon::ChevronRight
        };
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_1p5()
            .px_2()
            .py_1()
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(tokens::text_ui())
            .font_semibold()
            .text_color(cx.theme().foreground)
            .hover(|h| h.bg(cx.theme().secondary))
            .on_click(on_click)
            .child(Icon::new(chevron).xsmall().text_color(cx.theme().muted_foreground))
            .child(div().min_w(px(0.)).truncate().child(Label::new(label)))
            .into_any_element()
    }

    fn render_tree_item(&self, section: SettingsSection, indented: bool, cx: &mut Context<Self>) -> AnyElement {
        let active = self.section == section;
        self.render_nav_button(
            format!("settings-nav-{section:?}"),
            section.label(),
            section.icon(),
            active,
            indented,
            cx.listener(move |this, _, _, cx| {
                this.section = section;
                cx.notify();
            }),
        )
    }

    fn render_nav_button(
        &self,
        id: impl Into<gpui_kit::ElementId>,
        label: String,
        icon: LucideIcon,
        active: bool,
        indented: bool,
        on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
    ) -> AnyElement {
        let btn = Button::new(id)
            .ghost()
            .small()
            .selected(active)
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w(px(0.))
                    .items_center()
                    .gap_2()
                    .when(indented, |d| d.pl_4())
                    .child(Icon::new(icon).small())
                    .child(div().min_w(px(0.)).truncate().child(Label::new(label))),
            )
            .on_click(on_click);
        btn.into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        if self.error.is_none() && !self.saving && self.notice.is_none() {
            return div().into_any_element();
        }
        let mut feedback = div().flex().flex_col().gap_1().px_5().pt_2();
        if let Some(error) = &self.error {
            feedback = feedback.child(
                div()
                    .text_color(cx.theme().danger)
                    .child(Label::new(error.clone()).text_color(cx.theme().danger)),
            );
        }
        if self.saving {
            feedback = feedback.child(muted("Saving settings…".to_owned(), cx));
        }
        if let Some(notice) = &self.notice {
            feedback = feedback.child(muted(notice.clone(), cx));
        }
        feedback.into_any_element()
    }

    fn render_footer(&self, palette: crate::app::theme::IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .flex_shrink_0()
            .px_4()
            .py_2p5()
            .bg(palette.shell_bg)
            .border_t_1()
            .border_color(palette.island_border)
            .child(muted("Local-first settings store".to_owned(), cx))
            .child(self.render_footer_actions(cx))
            .into_any_element()
    }

    fn render_footer_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("settings-cancel")
                    .secondary()
                    .small()
                    .label(tr("common.cancel"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.reset_pending_inputs(window, cx);
                        cx.emit(SettingsEvent::Close);
                    })),
            )
            .child(
                Button::new("settings-apply")
                    .secondary()
                    .small()
                    .label("Apply")
                    .disabled(self.loading || self.saving)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let _ = this.flush_pending_inputs(cx);
                    })),
            )
            .child(
                Button::new("settings-ok")
                    .primary()
                    .small()
                    .label("OK")
                    .disabled(self.loading || self.saving)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.flush_pending_inputs(cx) {
                            cx.emit(SettingsEvent::Close);
                        }
                    })),
            )
            .into_any_element()
    }

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.section == SettingsSection::Plugins {
            return self.render_plugins_section(cx);
        }
        if self.loading && self.settings.is_none() {
            return GroupBox::new()
                .outline()
                .title("Application settings")
                .child(muted(tr("common.loading"), cx))
                .into_any_element();
        }
        let Some(settings) = &self.settings else {
            return GroupBox::new()
                .outline()
                .title("Application settings")
                .child(muted(
                    "Settings are not loaded. Reload to read them from the metadata store.".to_owned(),
                    cx,
                ))
                .child(
                    Button::new("settings-load-empty")
                        .primary()
                        .label("Load settings")
                        .on_click(cx.listener(|this, _, _, cx| this.reload(cx))),
                )
                .into_any_element();
        };

        let content = match self.section {
            SettingsSection::General | SettingsSection::Database => self.render_general(settings, cx),
            SettingsSection::Appearance => self.render_appearance(settings, cx),
            SettingsSection::DataSharing => self.render_data_sharing(cx),
            SettingsSection::Editor => self.render_editor(settings, cx),
            SettingsSection::DataGrid => self.render_data_grid(settings, cx),
            SettingsSection::Keybindings => self.render_keybindings_section(settings, cx),
            SettingsSection::Plugins => unreachable!(),
            SettingsSection::Language => self.render_language(settings, cx),
        };
        div().max_w(px(760.)).child(content).into_any_element()
    }

    fn render_general(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let mut group = GroupBox::new()
            .outline()
            .title("Database & General")
            .child(self.render_switch_row(
                "settings-restore-tabs",
                tr("settings.general_restore_tabs_on_startup"),
                "Reopen open connections, active section, and draft SQL tabs on launch.".to_owned(),
                settings.restore_tabs_on_startup,
                cx.listener(|this, checked, _, cx| this.set_restore_tabs(*checked, cx)),
                cx,
            ))
            .child(
                self.render_policy_enforced_row(
                    "policy-confirm-destructive",
                    tr("settings.general_confirm_destructive_queries"),
                    concat!(
                        "Confirmation before executing DROP, TRUNCATE, DELETE, or UPDATE ",
                        "statements is required by the safety policy."
                    )
                    .to_owned(),
                    cx,
                ),
            );

        if let Some(connection) = &self.connection {
            group = group.child(self.render_startup_connection_row(connection, settings, cx));
        }
        group = group.child(self.render_update_check(settings, cx));
        group = group.child(self.render_idle_disconnect(settings.idle_disconnect_minutes, cx));
        group.into_any_element()
    }

    fn render_update_check(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let mut rows = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.render_switch_row(
                "settings-check-for-updates",
                tr("settings.general_check_for_updates"),
                "Ask GitHub for a newer release on launch. Nothing about you or your data is sent.".to_owned(),
                settings.check_for_updates,
                cx.listener(|this, checked, _, cx| this.set_check_for_updates(*checked, cx)),
                cx,
            ))
            .child(
                div().flex().child(
                    Button::new("settings-check-for-updates-now")
                        .outline()
                        .label(tr("settings.general_check_for_updates_now"))
                        .on_click(cx.listener(|this, _, _, cx| this.check_for_updates_now(cx))),
                ),
            );
        if let Some(status) = &self.update_status {
            rows = rows.child(muted(status.clone(), cx));
        }
        if let Some(url) = self.update_page_url.clone() {
            let open = Button::new("settings-open-release-page")
                .outline()
                .label("Open release page")
                .on_click(move |_, _, cx| cx.open_url(&url));
            rows = rows.child(div().flex().child(open));
        }
        rows.into_any_element()
    }

    fn render_idle_disconnect(&self, current: u32, cx: &mut Context<Self>) -> AnyElement {
        let mut presets = div().flex().flex_wrap().items_center().gap_1p5();
        for minutes in [0, 5, 15, 30, 60] {
            let label = match minutes {
                0 => "Never".to_owned(),
                _ => format!("{minutes} min"),
            };
            let button = Button::new(format!("settings-idle-disconnect-{minutes}"))
                .label(label)
                .disabled(self.loading || self.saving)
                .on_click(cx.listener(move |this, _, _, cx| this.set_idle_disconnect(minutes, cx)));
            presets = presets.child(if current == minutes {
                button.primary()
            } else {
                button.secondary()
            });
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Label::new("Disconnect idle connections"))
            .child(muted(
                "Closes the server session and SSH tunnel; tabs stay open. A connection with an open transaction is never closed.".to_owned(),
                cx,
            ))
            .child(presets)
            .into_any_element()
    }

    fn render_result_memory(&self, current: u32, cx: &mut Context<Self>) -> AnyElement {
        let mut presets = div().flex().flex_wrap().items_center().gap_1p5();
        for megabytes in [64, 256, 1024, 0] {
            let label = match megabytes {
                0 => "No limit".to_owned(),
                _ => format!("{megabytes} MB"),
            };
            let button = Button::new(format!("settings-result-memory-{megabytes}"))
                .label(label)
                .disabled(self.loading || self.saving)
                .on_click(cx.listener(move |this, _, _, cx| this.set_result_memory(megabytes, cx)));
            presets = presets.child(if current == megabytes {
                button.primary()
            } else {
                button.secondary()
            });
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Label::new("Result memory per query tab"))
            .child(muted(
                "Rows past this budget are dropped from the grid, with a warning.".to_owned(),
                cx,
            ))
            .child(presets)
            .into_any_element()
    }

    fn render_data_sharing(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                GroupBox::new()
                    .outline()
                    .title(tr("gpui.section_data_sharing"))
                    .child(
                        self.render_policy_enforced_row(
                            "policy-local-first",
                            "Local-first & private by default".to_owned(),
                            "DB Pro does not send crash reports, SQL text, schemas, or usage analytics off your \
                             machine."
                                .to_owned(),
                            cx,
                        ),
                    )
                    .child(muted(
                        "All connections, query history, and settings are stored locally on disk.".to_owned(),
                        cx,
                    )),
            )
            .child(self.render_workspace_profile(cx))
            .child(self.render_diagnostics_bundle(cx))
            .into_any_element()
    }

    fn render_diagnostics_bundle(&self, cx: &mut Context<Self>) -> AnyElement {
        GroupBox::new()
            .outline()
            .title("Diagnostics")
            .child(muted(
                "Export a .zip of recent app logs for a support request. Passwords, tokens, and other \
                 credentials are scrubbed before they are ever written to a log file; the secrets store itself \
                 is never included."
                    .to_owned(),
                cx,
            ))
            .child(
                Button::new("settings-export-diagnostics-bundle")
                    .secondary()
                    .label("Export Diagnostics Bundle…")
                    .disabled(self.diagnostics_export_in_progress)
                    .on_click(cx.listener(|this, _, window, cx| this.export_diagnostics_bundle(window, cx))),
            )
            .into_any_element()
    }

    fn render_plugins_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self
            .plugins_search_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_default();
        let filtered = filter_plugins(&query, self.plugins_tab);
        let selected = filtered
            .iter()
            .copied()
            .find(|p| p.id == self.selected_plugin_id)
            .or_else(|| filtered.first().copied())
            .unwrap_or(&BUNDLED_PLUGINS[0]);

        let mut root = div()
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .h(px(480.))
            .child(self.render_plugins_toolbar(cx));
        if self.plugins_tab == PluginsTab::Marketplace {
            root = root.child(self.render_marketplace_banner(cx));
        }
        root.child(
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h(px(0.))
                .gap_3()
                .overflow_hidden()
                .child(self.render_plugin_list(&filtered, selected.id, cx))
                .child(self.render_plugin_detail(selected, cx)),
        )
        .into_any_element()
    }

    fn render_plugins_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let tab_idx = PluginsTab::ALL.iter().position(|t| *t == self.plugins_tab).unwrap_or(0);
        let tabs = TabBar::new("settings-plugins-tabs")
            .segmented()
            .small()
            .selected_index(tab_idx)
            .children(PluginsTab::ALL.iter().map(|t| Tab::new().label(t.label())))
            .on_click(cx.listener(|this, idx: &usize, _, cx| {
                if let Some(&tab) = PluginsTab::ALL.get(*idx) {
                    this.plugins_tab = tab;
                    cx.notify();
                }
            }));
        let search = self
            .plugins_search_input
            .as_ref()
            .map(|input| div().w(px(260.)).child(Input::new(input).small()).into_any_element())
            .unwrap_or_else(|| div().into_any_element());
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(tabs)
            .child(search)
            .into_any_element()
    }

    fn render_marketplace_banner(&self, cx: &Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let text = "Local Bundled Registry — All database engines and IDE tools ship natively \
                    in DB Pro without remote downloads.";
        div()
            .px_3()
            .py_2()
            .rounded(tokens::radius_sm())
            .bg(palette.shell_bg)
            .border_1()
            .border_color(palette.island_border)
            .text_size(tokens::text_caption())
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    }

    fn render_plugin_list(
        &self,
        plugins: &[&'static BundledPlugin],
        selected_id: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let mut list = div().flex().flex_col().gap_1().p_1p5();
        for plugin in plugins {
            let is_selected = plugin.id == selected_id;
            let enabled = !self.disabled_plugins.contains(plugin.id);
            let plugin_id = plugin.id;
            list = list.child(
                div()
                    .id(format!("plugin-row-{plugin_id}"))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2p5()
                    .py_2()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(is_selected, |el| el.bg(cx.theme().list_active))
                    .when(!is_selected, |el| el.hover(|h| h.bg(palette.button_bg)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_plugin_id = plugin_id;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.))
                            .flex_1()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(tokens::text_ui())
                                    .font_medium()
                                    .child(plugin.name),
                            )
                            .child(
                                div()
                                    .text_size(tokens::text_badge())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("{} · {}", plugin.category, plugin.version)),
                            ),
                    )
                    .child(
                        Switch::new(format!("plugin-switch-{plugin_id}"))
                            .checked(enabled)
                            .disabled(plugin.core_locked)
                            .on_change(cx.listener(move |this, _, _, cx| {
                                this.toggle_plugin_enabled(plugin_id, cx);
                            })),
                    ),
            );
        }
        div()
            .w(px(280.))
            .flex_shrink_0()
            .h_full()
            .min_h(px(0.))
            .rounded(tokens::radius_md())
            .bg(palette.shell_bg)
            .border_1()
            .border_color(palette.island_border)
            .overflow_y_scrollbar()
            .child(list)
            .into_any_element()
    }

    fn render_plugin_detail(&self, plugin: &'static BundledPlugin, cx: &mut Context<Self>) -> AnyElement {
        let palette = islands_palette(cx.theme());
        let enabled = !self.disabled_plugins.contains(plugin.id);
        let plugin_id = plugin.id;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .p_4()
            .gap_3()
            .rounded(tokens::radius_md())
            .bg(palette.shell_bg)
            .border_1()
            .border_color(palette.island_border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(tokens::text_panel_title())
                                    .font_semibold()
                                    .child(plugin.name),
                            )
                            .child(muted(
                                format!("{} · {} · Native Rust", plugin.category, plugin.version),
                                cx,
                            )),
                    )
                    .child(
                        Button::new("plugin-detail-toggle")
                            .secondary()
                            .small()
                            .disabled(plugin.core_locked)
                            .label(if plugin.core_locked {
                                "Core Bundled"
                            } else if enabled {
                                "Disable"
                            } else {
                                "Enable"
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_plugin_enabled(plugin_id, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .pt_2()
                    .border_t_1()
                    .border_color(palette.island_border)
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Label::new("Overview"))
                    .child(muted(plugin.summary.to_owned(), cx))
                    .child(Label::new(plugin.details)),
            )
            .into_any_element()
    }

    /// `key` identifies the policy in the accessibility tree, whatever its title says.
    fn render_policy_enforced_row(
        &self,
        key: &'static str,
        title: String,
        description: String,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .id(key)
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_0p5()
                    .child(Label::new(title))
                    .child(muted(description, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().secondary)
                    .text_size(tokens::text_badge())
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(LucideIcon::Lock).xsmall())
                    .child("Policy enforced"),
            )
            .into_any_element()
    }

    fn render_startup_connection_row(
        &self,
        connection: &db_pro_protocol::UiConnectionSummary,
        settings: &Settings,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_default = settings.default_connection_id.as_deref() == Some(connection.id.as_str());
        let db_short = if connection.database.contains('/') || connection.database.contains('\\') {
            std::path::Path::new(&connection.database)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&connection.database)
        } else {
            &connection.database
        };
        let target = format!("{} · {} · {db_short}", connection.name, connection.driver);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .pt_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_size(tokens::text_ui())
                            .child(Label::new("Startup connection")),
                    )
                    .child(muted(target, cx)),
            )
            .child(
                Button::new("settings-default-connection")
                    .secondary()
                    .small()
                    .label(if is_default { "Clear default" } else { "Use on startup" })
                    .disabled(self.loading || self.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_default_connection(cx))),
            )
            .into_any_element()
    }

    fn render_appearance(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        GroupBox::new()
            .outline()
            .title(tr("gpui.section_appearance_motion"))
            .child(self.render_theme_mode_row(&settings.theme, cx))
            .child(self.render_switch_row(
                "settings-reduce-motion",
                tr("gpui.reduce_motion"),
                tr("gpui.reduce_motion_desc"),
                settings.reduce_motion,
                cx.listener(|this, checked, _, cx| this.set_reduce_motion(*checked, cx)),
                cx,
            ))
            .child(muted(
                format!("UI Zoom: {:.0}% (Cmd+= / Cmd+- / Cmd+0)", settings.ui_zoom * 100.0),
                cx,
            ))
            .into_any_element()
    }

    fn render_theme_mode_row(&self, theme: &str, cx: &mut Context<Self>) -> AnyElement {
        const MODES: [&str; 3] = ["system", "light", "dark"];
        let selected = match theme.trim().to_ascii_lowercase().as_str() {
            "system" => 0,
            "light" => 1,
            _ => 2,
        };
        div()
            .flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_0p5()
                    .child(Label::new(tr("gpui.theme_mode")))
                    .child(muted(tr("gpui.theme_mode_desc"), cx)),
            )
            .child(
                div().flex_shrink_0().child(
                    TabBar::new("settings-theme-mode")
                        .segmented()
                        .selected_index(selected)
                        .children([
                            Tab::new().label("Sync with OS"),
                            Tab::new().label("Islands Light"),
                            Tab::new().label("Islands Dark"),
                        ])
                        .on_click(cx.listener(|this, index: &usize, window, cx| {
                            if let Some(mode) = MODES.get(*index) {
                                this.set_theme_mode(mode, window, cx);
                            }
                        })),
                ),
            )
            .into_any_element()
    }

    fn render_editor(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let font_input = self.render_small_input(self.font_size_input.as_ref());
        let tab_input = self.render_small_input(self.tab_width_input.as_ref());
        let note = format!(
            "Font size: {} px ({MIN_FONT_SIZE}–{MAX_FONT_SIZE}) · \
             Tab width: {} spaces ({MIN_TAB_WIDTH}–{MAX_TAB_WIDTH}).",
            settings.editor_font_size, settings.tab_width
        );

        GroupBox::new()
            .outline()
            .title(tr("settings.section_editor"))
            .child(self.render_editor_presets(settings, cx))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_4()
                    .child(labeled_field(tr("gpui.editor_font_size"), font_input))
                    .child(labeled_field(tr("gpui.tab_width"), tab_input))
                    .child(
                        Button::new("settings-save-editor")
                            .primary()
                            .label(tr("common.save"))
                            .disabled(self.loading || self.saving)
                            .on_click(cx.listener(|this, _, _, cx| this.save_editor_settings(cx))),
                    ),
            )
            .child(muted(note, cx))
            .into_any_element()
    }

    fn render_editor_presets(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        const FONT_PRESETS: [f32; 4] = [12.0, 13.0, 14.0, 16.0];
        const TAB_PRESETS: [u8; 2] = [2, 4];
        let current_tab = settings.tab_width;
        let current_font = settings.editor_font_size;
        let mut row = div().flex().flex_wrap().items_center().gap_1p5();
        for size in FONT_PRESETS {
            let active = (current_font - size).abs() < 0.01;
            let btn = Button::new(format!("settings-font-preset-{size}"))
                .label(format!("{size:.0} px"))
                .disabled(self.loading || self.saving)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.apply_editor_preset(size, current_tab, window, cx);
                }));
            row = row.child(if active { btn.primary() } else { btn.secondary() });
        }
        row = row.child(div().w(px(8.)));
        for spaces in TAB_PRESETS {
            let active = current_tab == spaces;
            let btn = Button::new(format!("settings-tab-preset-{spaces}"))
                .label(format!("{spaces} spaces"))
                .disabled(self.loading || self.saving)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.apply_editor_preset(current_font, spaces, window, cx);
                }));
            row = row.child(if active { btn.primary() } else { btn.secondary() });
        }
        row.into_any_element()
    }

    fn render_small_input(
        &self,
        input: Option<&gpui_kit::Entity<gpui_kit::component::input::InputState>>,
    ) -> AnyElement {
        input
            .map(|input| {
                div()
                    .w(px(140.))
                    .child(Input::new(input).disabled(self.loading || self.saving))
                    .into_any_element()
            })
            .unwrap_or_else(|| div().into_any_element())
    }

    fn render_data_grid(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let input = self.render_small_input(self.page_size_input.as_ref());
        GroupBox::new()
            .outline()
            .title(tr("settings.section_data_grid"))
            .child(self.render_page_size_presets(settings.page_size, cx))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_2()
                    .child(labeled_field(tr("gpui.page_size"), input))
                    .child(
                        Button::new("settings-save-page-size")
                            .primary()
                            .label(tr("common.save"))
                            .disabled(self.loading || self.saving)
                            .on_click(cx.listener(|this, _, _, cx| this.save_page_size(cx))),
                    ),
            )
            .child(muted(
                format!(
                    "Stored value: {} rows. Allowed range: {MIN_PAGE_SIZE} to {MAX_PAGE_SIZE}.",
                    settings.page_size
                ),
                cx,
            ))
            .child(self.render_result_memory(settings.result_memory_mb, cx))
            .into_any_element()
    }

    fn render_page_size_presets(&self, current: u32, cx: &mut Context<Self>) -> AnyElement {
        const PAGE_PRESETS: [u32; 4] = [50, 100, 250, 500];
        let mut presets = div().flex().flex_wrap().items_center().gap_1p5();
        for rows in PAGE_PRESETS {
            let active = current == rows;
            let btn = Button::new(format!("settings-page-preset-{rows}"))
                .label(format!("{rows} rows"))
                .disabled(self.loading || self.saving)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.apply_page_size_preset(rows, window, cx);
                }));
            presets = presets.child(if active { btn.primary() } else { btn.secondary() });
        }
        presets.into_any_element()
    }

    fn render_language(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let current = UiLanguage::from_code(&settings.language);
        let mut buttons = div().flex().flex_wrap().gap_2();
        for language in UiLanguage::ALL {
            let active = *language == current;
            let lang = *language;
            let btn = Button::new(format!("settings-lang-{}", lang.code()))
                .label(lang.label())
                .disabled(self.loading || self.saving)
                .on_click(cx.listener(move |this, _, _, cx| this.set_language(lang, cx)));
            buttons = buttons.child(if active { btn.primary() } else { btn.secondary() });
        }

        GroupBox::new()
            .outline()
            .title(tr("gpui.section_language"))
            .child(muted(tr("gpui.language_desc"), cx))
            .child(buttons)
            .into_any_element()
    }

    fn render_switch_row(
        &self,
        id: &'static str,
        title: String,
        subtitle: String,
        checked: bool,
        on_change: impl Fn(&bool, &mut Window, &mut gpui_kit::App) + 'static,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .id(id)
            .flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_0p5()
                    .child(Label::new(title.clone()))
                    .child(muted(subtitle, cx)),
            )
            .child(
                div().flex_shrink_0().child(
                    Switch::new(id)
                        .accessibility_label(title)
                        .checked(checked)
                        .disabled(self.loading || self.saving)
                        .on_change(on_change),
                ),
            )
            .into_any_element()
    }

    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        self.reset_load_state();
        self.ensure_loaded(cx);
    }
}

#[track_caller]
fn labeled_field(label: String, field: AnyElement) -> gpui_kit::Div {
    div().flex().flex_col().gap_1().child(keyed_label(label)).child(field)
}

#[track_caller]
fn muted(text: String, cx: &Context<SettingsPanel>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(keyed_label(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
