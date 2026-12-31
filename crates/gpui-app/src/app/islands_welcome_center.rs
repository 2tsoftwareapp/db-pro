//! Welcome (onboarding) center: tab strip, connect actions, driver cards and quick actions.

use std::net::Ipv6Addr;

use db_pro_core::domain::connection::DriverType;
use db_pro_protocol::{UiConnectionSummary, UiDriver};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::Input,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, AnyElement, ClickEvent, Context, Hsla, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window,
};

use super::connection_editor_view::DIALOG_DRIVERS;
use super::keybindings::{format_chord_label, resolved_shortcut};
use super::preferences::AppSettings;
use super::theme::{driver_accent_color, driver_short_tag, surface_card, surface_lowest};
use super::tokens;
use super::MigrationShell;

const SAVED_CONNECTION_LIMIT: usize = 8;
const TARGET_UNAVAILABLE: &str = "Target unavailable";

fn welcome_connections(connections: &[UiConnectionSummary]) -> (&[UiConnectionSummary], usize) {
    let (visible, remaining) = connections.split_at(connections.len().min(SAVED_CONNECTION_LIMIT));
    (visible, remaining.len())
}

pub(super) fn saved_connection_target(connection: &UiConnectionSummary) -> String {
    let database = connection.database.trim();
    match DriverType::from_name(&connection.driver) {
        Some(DriverType::SQLite | DriverType::DuckDb) => {
            let file_name = database.rsplit(['/', '\\']).next().unwrap_or_default();
            if database.contains("://") || database.starts_with("file:") {
                return TARGET_UNAVAILABLE.into();
            }
            if file_name == ":memory:" {
                return file_name.into();
            }
            safe_database_name(file_name).unwrap_or(TARGET_UNAVAILABLE).into()
        }
        Some(DriverType::MongoDb) => connection
            .mongo_uri
            .as_deref()
            .and_then(mongo_target)
            .or_else(|| network_target(connection))
            .unwrap_or_else(|| TARGET_UNAVAILABLE.into()),
        _ => network_target(connection).unwrap_or_else(|| TARGET_UNAVAILABLE.into()),
    }
}

fn safe_database_name(name: &str) -> Option<&str> {
    (!name.is_empty()
        && !name.contains(['/', '\\', ':', '@', '?', '#', '%', '=', ';'])
        && !name.chars().any(char::is_control))
    .then_some(name)
}

fn safe_host(host: &str) -> Option<String> {
    if !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)) {
        return Some(host.into());
    }
    let address = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host);
    address.parse::<Ipv6Addr>().ok().map(|ip| format!("[{ip}]"))
}

fn network_target(connection: &UiConnectionSummary) -> Option<String> {
    let mut target = safe_host(connection.host.trim())?;
    if connection.port != 0 {
        target.push_str(&format!(":{}", connection.port));
    }
    append_database(&mut target, connection.database.trim());
    Some(target)
}

fn mongo_target(uri: &str) -> Option<String> {
    let rest = uri
        .strip_prefix("mongodb://")
        .or_else(|| uri.strip_prefix("mongodb+srv://"))?;
    let location = rest.split(['?', '#']).next()?;
    let (authority, database) = location.split_once('/').unwrap_or((location, ""));
    if database.contains('@') {
        return None;
    }
    // Legacy URIs can contain userinfo. Only validated endpoints reach the label.
    let hosts = authority.rsplit('@').next()?;
    let mut endpoints = Vec::new();
    for endpoint in hosts.split(',') {
        if let Some(host) = safe_host(endpoint) {
            endpoints.push(host);
        } else {
            let (host, port) = endpoint.rsplit_once(':')?;
            endpoints.push(format!("{}:{}", safe_host(host)?, port.parse::<u16>().ok()?));
        }
    }
    let mut target = endpoints.join(", ");
    append_database(&mut target, database);
    Some(target)
}

fn append_database(target: &mut String, database: &str) {
    if let Some(database) = safe_database_name(database) {
        target.push('/');
        target.push_str(database);
    }
}

fn driver_detail(driver: UiDriver) -> &'static str {
    match driver {
        UiDriver::Postgres => "Port 5432 \u{b7} TLS",
        UiDriver::Mysql => "Port 3306 \u{b7} TLS",
        UiDriver::Sqlite => "Local .db file",
        UiDriver::SqlServer => "TDS \u{b7} 1433",
        UiDriver::Oracle => "Port 1521",
        UiDriver::MongoDb => "Port 27017",
        UiDriver::DuckDb => "Local .duckdb file",
    }
}

/// Display label of a command's current shortcut, including user overrides.
pub(super) fn shortcut_label(command_id: &str, cx: &Context<MigrationShell>) -> String {
    let overrides = cx
        .try_global::<AppSettings>()
        .map(|settings| settings.0.keybindings.clone())
        .unwrap_or_default();
    format_chord_label(&resolved_shortcut(&overrides, command_id), cfg!(target_os = "macos"))
}

impl MigrationShell {
    pub(super) fn render_center_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .child(self.render_welcome_tab_strip(cx))
            .child(
                div().flex_1().min_h_0().overflow_y_scrollbar().child(
                    div()
                        .w_full()
                        .min_h_full()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .items_center()
                        .p_8()
                        .child(
                            div()
                                .w_full()
                                .max_w(tokens::welcome_content_width())
                                .flex()
                                .flex_col()
                                .gap_6()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_4()
                                        .pb_4()
                                        .border_b_1()
                                        .border_color(cx.theme().border)
                                        .child(self.render_welcome_header(cx))
                                        .child(self.render_quick_connect(cx)),
                                )
                                .children(self.render_welcome_connections(cx))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .items_start()
                                        .gap_6()
                                        .child(self.render_driver_cards(cx))
                                        .child(self.render_quick_actions(cx)),
                                ),
                        ),
                ),
            )
            .into_any_element()
    }

    fn render_welcome_tab_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_end()
            .h_10()
            .flex_shrink_0()
            .px_4()
            .gap_1()
            .bg(cx.theme().sidebar)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h_8()
                    .px_4()
                    .rounded_t(cx.theme().radius)
                    .border_1()
                    .border_b_0()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .text_size(tokens::welcome_caption())
                    .font_medium()
                    .child(Icon::new(LucideIcon::House).xsmall().text_color(cx.theme().info))
                    .child("Welcome"),
            )
            .child(
                div().h_8().flex().items_center().child(
                    Button::new("welcome-tab-add")
                        .ghost()
                        .size_7()
                        .icon(LucideIcon::Plus)
                        .tooltip("New Data Source")
                        .on_click(cx.listener(|this, _, window, cx| this.open_new_connection(window, cx))),
                ),
            )
            .into_any_element()
    }

    fn render_welcome_header(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .items_end()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_size(tokens::welcome_caption())
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().muted_foreground)
                            .child(div().size_1p5().rounded_full().bg(cx.theme().success))
                            .child(format!(
                                "DB Pro {} \u{b7} {} native drivers",
                                env!("CARGO_PKG_VERSION"),
                                DIALOG_DRIVERS.len()
                            )),
                    )
                    .child(
                        div()
                            .text_size(tokens::text_headline())
                            .font_semibold()
                            .child("Start by connecting a data source"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        secondary_button("welcome-load-sample", cx)
                            .child(Icon::new(LucideIcon::Play).xsmall().text_color(cx.theme().success))
                            .child(button_label("Load sample"))
                            .on_click(cx.listener(|this, _, _, cx| this.launch_demo_sqlite(cx))),
                    )
                    .child(
                        Button::new("welcome-new-data-source")
                            .primary()
                            .h_9()
                            .px_4()
                            .rounded(cx.theme().radius_lg)
                            .child(Icon::new(LucideIcon::Cable).xsmall())
                            .child(button_label("New Data Source"))
                            .child(mono_hint(shortcut_label("connection.new", cx), cx))
                            .on_click(cx.listener(|this, _, window, cx| this.open_new_connection(window, cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_quick_connect(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_9()
                    .flex()
                    .items_center()
                    .pl_3()
                    .rounded(cx.theme().radius_lg)
                    .border_1()
                    .border_color(if self.connect_url_focused {
                        cx.theme().info
                    } else {
                        cx.theme().border
                    })
                    .bg(surface_lowest(cx.theme()))
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(tokens::welcome_caption())
                    .child(Icon::new(LucideIcon::Link).xsmall().text_color(cx.theme().info))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.connect_url)
                                .appearance(false)
                                .text_size(tokens::welcome_caption()),
                        ),
                    ),
            )
            .child(
                secondary_button("welcome-quick-connect", cx)
                    .child(button_label("Quick Connect"))
                    .tooltip("Opens the connection editor filled in from the URL")
                    .on_click(cx.listener(|this, _, window, cx| this.submit_connect_url(window, cx))),
            )
            .into_any_element()
    }

    pub(super) fn submit_connect_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.connect_url.read(cx).value().to_string();
        if raw.trim().is_empty() {
            return;
        }
        if self.open_connection_from_url(&raw, window, cx) {
            // The URL may carry a password: do not keep it in the field.
            self.connect_url.update(cx, |input, cx| input.set_value("", window, cx));
        } else {
            self.feedback.notify_info(
                "Unrecognized connection URL",
                "Use a postgres://, mysql://, or sqlite:// URL.",
            );
            cx.notify();
        }
    }

    fn render_driver_card(
        &self,
        driver: UiDriver,
        name: &'static str,
        detail: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = name.strip_prefix("Microsoft ").unwrap_or(name);
        let key = name.split(" /").next().unwrap_or(name);
        let accent = driver_accent_color(key, cx.theme());
        div()
            .id(name)
            .flex()
            .items_center()
            .gap_2p5()
            .p_2p5()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(surface_card(cx.theme()))
            .cursor_pointer()
            .hover(|card| card.border_color(cx.theme().info))
            .child(render_icon_tile(LucideIcon::Database, accent, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(tokens::welcome_ui())
                            .font_medium()
                            .truncate()
                            .child(name),
                    )
                    .child(
                        div()
                            .text_size(tokens::welcome_caption())
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_color(cx.theme().muted_foreground)
                            .truncate()
                            .child(detail),
                    ),
            )
            .child(
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(accent.opacity(0.15))
                    .text_size(tokens::welcome_caption())
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(accent)
                    .child(driver_short_tag(key)),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.open_new_connection_with_driver(driver, None, window, cx);
            }))
            .into_any_element()
    }

    fn render_driver_cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let cards: Vec<AnyElement> = DIALOG_DRIVERS
            .into_iter()
            .map(|(name, driver)| self.render_driver_card(driver, name, driver_detail(driver), cx))
            .collect();

        let all = Button::new("welcome-all-sources")
            .text()
            .xsmall()
            .child(
                div()
                    .text_size(tokens::welcome_caption())
                    .font_medium()
                    .text_color(cx.theme().info)
                    .child("All data sources \u{2192}"),
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_all_data_sources_modal(window, cx)))
            .into_any_element();

        div()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(tokens::welcome_drivers_width())
            .min_w(tokens::welcome_column_min_width())
            .flex()
            .flex_col()
            .gap_2()
            .child(render_column_heading("POPULAR DRIVERS", all, cx))
            .child(div().grid().grid_cols(2).gap_2().children(cards))
            .into_any_element()
    }

    fn render_quick_actions_list(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(surface_card(cx.theme()))
            .overflow_hidden()
            .child(render_quick_action(
                "welcome-action-open-file",
                cx,
                Icon::new(LucideIcon::FolderOpen).text_color(cx.theme().warning),
                "Open local SQLite file",
                None,
                cx.listener(|this, _, window, cx| this.open_local_database(window, cx)),
            ))
            .child(div().h_px().bg(cx.theme().border))
            .child(render_quick_action(
                "welcome-action-scratch",
                cx,
                Icon::new(LucideIcon::Terminal).text_color(cx.theme().cyan),
                "New scratch SQL file",
                None,
                cx.listener(|this, _, _, cx| this.new_welcome_scratch(cx)),
            ))
            .child(div().h_px().bg(cx.theme().border))
            .child(render_quick_action(
                "welcome-action-palette",
                cx,
                Icon::new(LucideIcon::Search).text_color(cx.theme().magenta),
                "Command palette",
                Some(shortcut_label("palette.commands", cx)),
                cx.listener(|this, _, window, cx| this.open_command_palette(window, cx)),
            ))
            .into_any_element()
    }

    fn render_welcome_connections(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (visible, remaining) = welcome_connections(self.connections.as_deref()?);
        if visible.is_empty() {
            return None;
        }
        let heading = div()
            .text_size(tokens::welcome_caption())
            .font_medium()
            .text_color(cx.theme().muted_foreground)
            .child("SAVED CONNECTIONS");
        let rows = visible
            .iter()
            .map(|connection| self.render_welcome_connection(connection, cx));
        let list = div()
            .flex()
            .flex_col()
            .gap_1()
            .children(rows)
            .children((remaining > 0).then(|| {
                div()
                    .text_size(tokens::welcome_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{remaining} more in the sidebar"))
            }));
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(heading)
                .child(list)
                .into_any_element(),
        )
    }

    fn render_welcome_connection(&self, connection: &UiConnectionSummary, cx: &mut Context<Self>) -> Button {
        let selected = connection.clone();
        let tag = match DriverType::from_name(&connection.driver) {
            Some(DriverType::DuckDb) => "DuckDB",
            _ => driver_short_tag(&connection.driver),
        };
        Button::new(format!("welcome-saved-{}", connection.id))
            .ghost()
            .w_full()
            .h_11()
            .accessibility_label(connection.name.clone())
            .on_click(cx.listener(move |this, _, _, cx| this.open_connection(selected.clone(), cx)))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Icon::new(LucideIcon::Database)
                            .small()
                            .text_color(driver_accent_color(&connection.driver, cx.theme())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(tokens::welcome_ui())
                                    .font_medium()
                                    .child(connection.name.clone()),
                            )
                            .child(
                                mono_hint(saved_connection_target(connection), cx)
                                    .truncate()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .child(
                        mono_hint(tag, cx)
                            .flex_shrink_0()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
    }

    fn render_quick_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let hint = div()
            .flex()
            .items_center()
            .text_size(tokens::welcome_caption())
            .font_family(cx.theme().mono_font_family.clone())
            .text_color(cx.theme().muted_foreground)
            .child("Keyboard")
            .into_any_element();

        div()
            .flex_grow(1.0)
            .flex_shrink(1.0)
            .flex_basis(tokens::welcome_actions_width())
            .min_w(tokens::welcome_column_min_width())
            .flex()
            .flex_col()
            .gap_2()
            .child(render_column_heading("QUICK ACTIONS", hint, cx))
            .child(self.render_quick_actions_list(cx))
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/islands_welcome_center_tests.rs"]
mod tests;

pub(super) fn render_icon_tile(icon: LucideIcon, accent: Hsla, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .size_7()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(accent.opacity(0.25))
        .bg(accent.opacity(0.15))
        .child(Icon::new(icon).small().text_color(accent))
        .into_any_element()
}

/// Bordered 36px button on the raised surface.
pub(super) fn secondary_button(id: &'static str, cx: &Context<MigrationShell>) -> Button {
    Button::new(id)
        .outline()
        .h_9()
        .px_4()
        .rounded(cx.theme().radius_lg)
        .bg(cx.theme().secondary)
}

pub(super) fn button_label(label: &'static str) -> gpui_kit::Div {
    div().text_size(tokens::welcome_caption()).font_medium().child(label)
}

pub(super) fn mono_hint(text: impl Into<gpui_kit::SharedString>, cx: &Context<MigrationShell>) -> gpui_kit::Div {
    div()
        .text_size(tokens::welcome_caption())
        .font_family(cx.theme().mono_font_family.clone())
        .child(text.into())
}

/// Keycap for a keyboard shortcut.
pub(super) fn keycap(text: String, cx: &Context<MigrationShell>) -> gpui_kit::Div {
    mono_hint(text, cx)
        .px_1p5()
        .py_0p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().muted)
        .text_color(cx.theme().muted_foreground)
}

fn render_column_heading(title: &'static str, trailing: AnyElement, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .text_size(tokens::welcome_caption())
        .font_medium()
        .text_color(cx.theme().muted_foreground)
        .child(title)
        .child(trailing)
        .into_any_element()
}

fn render_quick_action(
    id: &'static str,
    cx: &Context<MigrationShell>,
    icon: Icon,
    label: &'static str,
    shortcut: Option<String>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    Button::new(id)
        .ghost()
        .w_full()
        .h_11()
        .rounded(gpui_kit::Pixels::ZERO)
        .on_click(on_click)
        .child(
            div()
                .flex()
                .items_center()
                .w_full()
                .gap_2p5()
                .child(icon.small())
                .child(div().flex_1().text_size(tokens::welcome_ui()).child(label))
                .children(shortcut.map(|keys| keycap(keys, cx))),
        )
        .into_any_element()
}
