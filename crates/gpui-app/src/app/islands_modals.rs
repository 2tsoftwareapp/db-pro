//! Native Islands modal dialogs for Online Help, Built-in Plugins, and All Data Sources picker.

use db_pro_core::domain::cloud_presets::{presets as cloud_presets, CloudConnectionPreset};
use db_pro_core::domain::connection::DriverType;
use db_pro_protocol::UiDriver;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement as _,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, px, AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window,
};

use super::islands_explorer::ALL_DRIVERS;
use super::theme::{driver_accent_color, driver_short_tag, islands_palette};
use super::tokens;
use super::MigrationShell;

#[derive(Clone)]
pub(super) enum WelcomeModal {
    Help,
    Plugins,
    AllDataSources(Entity<InputState>),
}

const SHORTCUTS: [(&str, &str); 9] = [
    ("Search Everywhere / Command Palette", "⌘K"),
    ("Run SQL Query / Selection", "⌘⏎"),
    ("Toggle Database Explorer Sidebar", "⌘B"),
    ("Save SQL Script", "⌘S"),
    ("New SQL Query Tab", "⌘T"),
    ("Switch Workspace Sections", "⌘1 – ⌘9"),
    ("Zoom In / Out / Reset", "⌘= / ⌘- / ⌘0"),
    ("Open Connection Properties", "⌘;"),
    ("Cancel Running Query", "Esc"),
];

const NATIVE_MODULES: [(&str, &str, &str); 10] = [
    (
        "PostgreSQL & Cloud SQL",
        "Native async driver, EXPLAIN visual plan, RLS, FDW, HypoPG advisor",
        "Engine",
    ),
    (
        "SQLite 3 (Embedded)",
        "Zero-config local DB, 1-click Demo SQLite, instant introspection",
        "Engine",
    ),
    (
        "MySQL / MariaDB",
        "Full schema browser, inline data editor, table copy & export",
        "Engine",
    ),
    (
        "Microsoft SQL Server & Azure SQL",
        "TDS native protocol, schema explorer, query workbench",
        "Engine",
    ),
    (
        "Oracle & MongoDB",
        "Enterprise Oracle SQL & native MongoDB collection/document workbench",
        "Engine",
    ),
    (
        "AI SQL Agent",
        "Context-aware SQL generation, schema Q&A, safe confirmation flow",
        "AI",
    ),
    (
        "Safe Change Journal",
        "1-click Undo, conflict detection, and Production Guard",
        "Safety",
    ),
    (
        "Index & Query Advisor",
        "EXPLAIN plan diagnostics & what-if index recommendations",
        "Perf",
    ),
    (
        "Masked Subset Clone",
        "FK-preserving PII-masked dataset cloning via YAML recipes",
        "Data",
    ),
    (
        "ER Diagram & Schema Compare",
        "Interactive table graph, live diff & migration SQL generator",
        "Tools",
    ),
];

impl MigrationShell {
    pub(super) fn open_all_data_sources_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Filter drivers or cloud providers…"));
        cx.subscribe(&search, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        self.welcome_modal = Some(WelcomeModal::AllDataSources(search));
        cx.notify();
    }

    pub(super) fn render_welcome_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let modal = self.welcome_modal.as_ref()?;
        let palette = islands_palette(cx.theme());

        let (title, subtitle, body) = match modal {
            WelcomeModal::Help => (
                "DB Pro — Quick Reference & Shortcuts",
                "Pure-Rust native Database IDE with DataGrip Islands workflow",
                self.render_help_modal_body(palette, cx),
            ),
            WelcomeModal::Plugins => (
                "Built-in Native Rust Plugins & Engines",
                "All database drivers and tools are compiled natively into DB Pro — zero JVM overhead",
                self.render_plugins_modal_body(palette, cx),
            ),
            WelcomeModal::AllDataSources(search) => (
                "All Data Sources & Cloud Providers",
                "Select a database engine, cloud preset, or import directly from a URL",
                self.render_all_sources_modal_body(search, palette, cx),
            ),
        };

        Some(self.render_welcome_modal_backdrop(title, subtitle, body, palette, cx))
    }

    fn render_welcome_modal_backdrop(
        &self,
        title: &'static str,
        subtitle: &'static str,
        body: AnyElement,
        palette: super::theme::IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id("welcome-modal-backdrop")
            .absolute()
            .inset_0()
            .bg(cx.theme().overlay)
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .on_click(cx.listener(|this, _, _, cx| {
                this.welcome_modal = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("welcome-modal-card")
                    .w(px(580.))
                    .max_h(px(620.))
                    .rounded(px(12.))
                    .bg(palette.island_bg)
                    .border_1()
                    .border_color(palette.island_border)
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(self.render_modal_header(title, subtitle, palette, cx))
                    .child(div().flex_1().min_h(px(0.)).overflow_y_scrollbar().p_5().child(body))
                    .child(self.render_modal_footer(palette, cx)),
            )
            .into_any_element()
    }

    fn render_modal_header(
        &self,
        title: &'static str,
        subtitle: &'static str,
        palette: super::theme::IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_5()
            .py_4()
            .border_b_1()
            .border_color(palette.island_border)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_size(tokens::text_panel_title())
                            .font_semibold()
                            .text_color(cx.theme().foreground)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(subtitle),
                    ),
            )
            .child(
                Button::new("welcome-modal-close")
                    .ghost()
                    .small()
                    .icon(LucideIcon::X)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.welcome_modal = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_modal_footer(&self, palette: super::theme::IslandsPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_5()
            .py_3()
            .border_t_1()
            .border_color(palette.island_border)
            .child(
                Button::new("modal-launch-demo")
                    .secondary()
                    .small()
                    .icon(LucideIcon::Play)
                    .label("Launch Demo SQLite")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.welcome_modal = None;
                        this.launch_demo_sqlite(cx);
                    })),
            )
            .child(
                Button::new("modal-done")
                    .primary()
                    .small()
                    .label("Close")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.welcome_modal = None;
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_help_modal_body(&self, palette: super::theme::IslandsPalette, cx: &Context<Self>) -> AnyElement {
        let mut rows = div().flex().flex_col().gap_1p5();
        for (action, chord) in SHORTCUTS {
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .rounded(px(6.))
                    .bg(palette.button_bg)
                    .border_1()
                    .border_color(palette.button_border)
                    .child(
                        div()
                            .text_size(tokens::text_ui())
                            .text_color(cx.theme().foreground)
                            .child(action),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.))
                            .bg(palette.active_pill_bg)
                            .text_size(tokens::text_badge())
                            .font_medium()
                            .text_color(cx.theme().foreground)
                            .child(chord),
                    ),
            );
        }
        rows.into_any_element()
    }

    fn render_plugins_modal_body(&self, palette: super::theme::IslandsPalette, cx: &Context<Self>) -> AnyElement {
        let mut rows = div().flex().flex_col().gap_2();
        for (name, desc, category) in NATIVE_MODULES {
            rows = rows.child(render_plugin_row(name, desc, category, palette, cx));
        }
        rows.into_any_element()
    }

    fn render_all_sources_modal_body(
        &self,
        search: &Entity<InputState>,
        palette: super::theme::IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let query = search.read(cx).value().trim().to_ascii_lowercase();
        let drivers: Vec<(&'static str, UiDriver)> = ALL_DRIVERS
            .iter()
            .copied()
            .filter(|(label, _)| query.is_empty() || label.to_ascii_lowercase().contains(&query))
            .collect();
        let presets: Vec<CloudConnectionPreset> = cloud_presets()
            .into_iter()
            .filter(|preset| preset_matches_filter(preset, &query))
            .collect();

        let mut list = div().flex().flex_col().gap_3().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().child(Input::new(search).small()))
                .child(
                    Button::new("all-sources-from-clipboard")
                        .secondary()
                        .small()
                        .icon(LucideIcon::Copy)
                        .label("From URL / Clipboard")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.welcome_modal = None;
                            this.open_new_connection_from_clipboard(window, cx);
                        })),
                ),
        );

        if !drivers.is_empty() {
            list = list.child(self.render_filtered_driver_rows(&drivers, palette, cx));
        }
        if !presets.is_empty() {
            list = list.child(self.render_filtered_cloud_rows(&presets, palette, cx));
        }
        if drivers.is_empty() && presets.is_empty() {
            list = list.child(
                div()
                    .py_6()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child("No data sources match your filter."),
            );
        }
        list.into_any_element()
    }

    fn render_filtered_driver_rows(
        &self,
        drivers: &[(&'static str, UiDriver)],
        palette: super::theme::IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut group = div().flex().flex_col().gap_1p5().child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child("DATABASE DRIVERS"),
        );
        for (idx, (label, driver)) in drivers.iter().enumerate() {
            let selected_driver = *driver;
            let accent = driver_accent_color(driver_short_tag(driver_name_for_ui(selected_driver)), cx.theme());
            group = group.child(
                Button::new(("all-sources-driver", idx))
                    .secondary()
                    .w_full()
                    .h(px(34.))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.welcome_modal = None;
                        this.open_new_connection_with_driver(selected_driver, None, window, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(Icon::new(LucideIcon::Database).size(px(14.)).text_color(accent))
                                    .child(div().text_size(tokens::text_ui()).child(*label)),
                            )
                            .child(
                                div()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(px(4.))
                                    .bg(palette.active_pill_bg)
                                    .text_size(tokens::text_badge())
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Driver"),
                            ),
                    ),
            );
        }
        group.into_any_element()
    }

    fn render_filtered_cloud_rows(
        &self,
        presets: &[CloudConnectionPreset],
        palette: super::theme::IslandsPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut group = div().flex().flex_col().gap_1p5().child(
            div()
                .text_size(tokens::text_badge())
                .text_color(cx.theme().muted_foreground)
                .child("CLOUD PROVIDER PRESETS"),
        );
        for (idx, preset) in presets.iter().enumerate() {
            let provider = preset.provider;
            let ui_driver = map_core_driver(preset.driver);
            let title = format!("{} · {}", provider.label(), driver_name_for_ui(ui_driver));
            group = group.child(
                Button::new(("all-sources-cloud", idx))
                    .secondary()
                    .w_full()
                    .h(px(34.))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.welcome_modal = None;
                        this.open_new_cloud_connection(provider, ui_driver, window, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w(px(0.))
                                    .child(Icon::new(LucideIcon::Server).size(px(14.)).text_color(cx.theme().cyan))
                                    .child(div().truncate().text_size(tokens::text_ui()).child(title)),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_1p5()
                                    .py_0p5()
                                    .rounded(px(4.))
                                    .bg(palette.active_pill_bg)
                                    .text_size(tokens::text_badge())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!(":{}", preset.default_port)),
                            ),
                    ),
            );
        }
        group.into_any_element()
    }
}

fn render_plugin_row(
    name: &'static str,
    desc: &'static str,
    category: &'static str,
    palette: super::theme::IslandsPalette,
    cx: &Context<MigrationShell>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_3()
        .py_2p5()
        .rounded(px(8.))
        .bg(palette.button_bg)
        .border_1()
        .border_color(palette.button_border)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .min_w(px(0.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(LucideIcon::Plug).size(px(13.)).text_color(cx.theme().blue))
                        .child(
                            div()
                                .text_size(tokens::text_ui())
                                .font_medium()
                                .text_color(cx.theme().foreground)
                                .child(name),
                        ),
                )
                .child(
                    div()
                        .text_size(tokens::text_caption())
                        .text_color(cx.theme().muted_foreground)
                        .child(desc),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .px_2()
                .py_0p5()
                .rounded(px(4.))
                .bg(palette.active_pill_bg)
                .text_size(tokens::text_badge())
                .text_color(cx.theme().success)
                .child(format!("{category} · Bundled")),
        )
        .into_any_element()
}

fn preset_matches_filter(preset: &CloudConnectionPreset, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let driver = driver_name_for_ui(map_core_driver(preset.driver)).to_ascii_lowercase();
    preset.provider.label().to_ascii_lowercase().contains(query)
        || driver.contains(query)
        || preset.host_hint.to_ascii_lowercase().contains(query)
        || preset.notes.to_ascii_lowercase().contains(query)
}

fn map_core_driver(driver: DriverType) -> UiDriver {
    match driver {
        DriverType::Postgres => UiDriver::Postgres,
        DriverType::Mysql => UiDriver::Mysql,
        DriverType::SqlServer => UiDriver::SqlServer,
        DriverType::Oracle => UiDriver::Oracle,
        DriverType::SQLite => UiDriver::Sqlite,
        DriverType::MongoDb => UiDriver::MongoDb,
        DriverType::DuckDb => UiDriver::DuckDb,
    }
}

fn driver_name_for_ui(driver: UiDriver) -> &'static str {
    match driver {
        UiDriver::Postgres => "PostgreSQL",
        UiDriver::Mysql => "MySQL",
        UiDriver::SqlServer => "SQL Server",
        UiDriver::Oracle => "Oracle",
        UiDriver::Sqlite => "SQLite",
        UiDriver::MongoDb => "MongoDB",
        UiDriver::DuckDb => "DuckDB",
    }
}
