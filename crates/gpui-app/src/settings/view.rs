use crate::app::tokens;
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
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _,
};
use gpui_kit::{div, px, AnyElement, Context, IntoElement, ParentElement as _, Render, Styled as _, Window};

use super::{
    SettingsPanel, SettingsSection, MAX_FONT_SIZE, MAX_PAGE_SIZE, MAX_TAB_WIDTH, MIN_FONT_SIZE, MIN_PAGE_SIZE,
    MIN_TAB_WIDTH,
};
use crate::app::i18n::{tr, UiLanguage};

impl Render for SettingsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_inputs(window, cx);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .w_full()
            .h_full()
            .min_h(px(0.))
            .gap_3()
            .p_3()
            .child(self.render_header(cx))
            .child(self.render_feedback(cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.))
                    .gap_4()
                    .child(self.render_section_nav(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .min_h(px(0.))
                            .overflow_y_scrollbar()
                            .child(self.render_body(cx)),
                    ),
            )
    }
}

impl SettingsPanel {
    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_size(tokens::text_panel_title())
                    .child(Label::new(tr("app.settings"))),
            )
            .into_any_element()
    }

    fn render_section_nav(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut nav = div()
            .flex()
            .flex_col()
            .w(px(188.))
            .flex_shrink_0()
            .gap_1()
            .pr_2()
            .border_r_1()
            .border_color(cx.theme().border);
        for candidate in SettingsSection::ALL {
            let active = self.section == candidate;
            let btn = Button::new(format!("settings-nav-{candidate:?}"))
                .ghost()
                .small()
                .selected(active)
                .w_full()
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(candidate.icon()).small())
                        .child(Label::new(candidate.label())),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.section = candidate;
                    cx.notify();
                }));
            nav = nav.child(btn);
        }
        nav.into_any_element()
    }

    fn render_feedback(&self, cx: &Context<Self>) -> AnyElement {
        let mut feedback = div().flex().flex_col().gap_1();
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

    fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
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
            SettingsSection::General => self.render_general(settings, cx),
            SettingsSection::Appearance => self.render_appearance(settings, cx),
            SettingsSection::Editor => self.render_editor(settings, cx),
            SettingsSection::DataGrid => self.render_data_grid(settings, cx),
            SettingsSection::Keybindings => self.render_keybindings_section(settings, cx),
            SettingsSection::Language => self.render_language(settings, cx),
        };
        div().max_w(px(720.)).child(content).into_any_element()
    }

    fn render_general(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let mut group = GroupBox::new()
            .outline()
            .title(tr("settings.section_general"))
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
        group.into_any_element()
    }

    fn render_policy_enforced_row(&self, title: String, description: String, cx: &Context<Self>) -> AnyElement {
        div()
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
                        .small()
                        .selected_index(selected)
                        .children([
                            Tab::new().label(tr("gpui.theme_system")),
                            Tab::new().label(tr("gpui.theme_light")),
                            Tab::new().label(tr("gpui.theme_dark")),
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
                .xsmall()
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
                .xsmall()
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
            .into_any_element()
    }

    fn render_page_size_presets(&self, current: u32, cx: &mut Context<Self>) -> AnyElement {
        const PAGE_PRESETS: [u32; 4] = [50, 100, 250, 500];
        let mut presets = div().flex().flex_wrap().items_center().gap_1p5();
        for rows in PAGE_PRESETS {
            let active = current == rows;
            let btn = Button::new(format!("settings-page-preset-{rows}"))
                .xsmall()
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
                .small()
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

fn labeled_field(label: String, field: AnyElement) -> gpui_kit::Div {
    div().flex().flex_col().gap_1().child(Label::new(label)).child(field)
}

fn muted(text: String, cx: &Context<SettingsPanel>) -> AnyElement {
    div()
        .text_size(tokens::text_caption())
        .text_color(cx.theme().muted_foreground)
        .child(Label::new(text).text_color(cx.theme().muted_foreground))
        .into_any_element()
}
