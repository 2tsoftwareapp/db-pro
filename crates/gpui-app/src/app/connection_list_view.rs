//! Connections Hub: search/filter, driver & environment chips, and crisp connection cards.

use crate::app::tokens;
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
    input::{Input, InputEvent, InputState},
    label::Label,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, px, AnyElement, AppContext as _, ClipboardItem, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Styled as _, Subscription, Window,
};

use super::connection_menu::{
    connection_menu_entries, connection_uri, open_button_label, ConnectionMenuAction, ConnectionMenuState, MenuEntry,
};
use super::i18n::tr;
use super::preferences::pinned_default_connection_id;
use super::theme::{driver_accent_color, driver_short_tag, environment_badge_color};
use super::workspace_section::WorkspaceSection;
use super::MigrationShell;

const DRIVER_FILTERS: [(&str, &str); 5] = [
    ("postgres", "PostgreSQL"),
    ("sqlite", "SQLite"),
    ("mysql", "MySQL"),
    ("sqlserver", "SQL Server"),
    ("oracle", "Oracle"),
];

const ENV_FILTERS: [&str; 3] = ["Development", "Staging", "Production"];

#[derive(Default)]
pub(super) struct ConnectionFilter {
    search: Option<(Entity<InputState>, Subscription)>,
    driver: Option<&'static str>,
    environment: Option<&'static str>,
    favorites_only: bool,
}

impl MigrationShell {
    pub(super) fn ensure_connection_filter_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.connection_filter.search.is_some() {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("gpui.connections_filter_placeholder")));
        let subscription = cx.subscribe(&input, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.connection_filter.search = Some((input, subscription));
    }

    fn connection_matches_filter(&self, connection: &UiConnectionSummary, cx: &Context<Self>) -> bool {
        if self.connection_filter.favorites_only && !connection.favorite {
            return false;
        }
        if let Some(driver) = self.connection_filter.driver {
            if !driver_matches(&connection.driver, driver) {
                return false;
            }
        }
        if let Some(environment) = self.connection_filter.environment {
            if !connection.environment.as_label().eq_ignore_ascii_case(environment) {
                return false;
            }
        }
        let query = self
            .connection_filter
            .search
            .as_ref()
            .map(|(input, _)| input.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        if query.is_empty() {
            return true;
        }
        let haystack = format!(
            "{} {} {} {} {} {} {}",
            connection.name,
            connection.driver,
            connection.database,
            connection.host,
            connection.environment.as_label(),
            connection.group.as_deref().unwrap_or(""),
            connection.tags.join(" ")
        )
        .to_lowercase();
        haystack.contains(&query)
    }

    fn render_connection_row(&self, connection: &UiConnectionSummary, cx: &mut Context<Self>) -> AnyElement {
        let is_open = self
            .workspaces
            .iter()
            .any(|workspace| workspace.connection.id == connection.id);
        let is_startup = pinned_default_connection_id(cx).as_deref() == Some(connection.id.as_str());
        let accent = driver_accent_color(&connection.driver, cx.theme());
        let state = ConnectionMenuState {
            is_open,
            is_pinned: is_startup,
            busy: self.pending_connect.is_some()
                || self.pending_editor_load_request.is_some()
                || self.delete.is_pending()
                || self.pending_disconnect.is_some(),
        };
        let entries = connection_menu_entries(state);
        let selected = connection.clone();
        let shell = cx.entity().downgrade();

        div()
            .id(format!("connection-row-{}", connection.id))
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .w_full()
            .p_4()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(if is_open {
                cx.theme().list_active_border
            } else {
                cx.theme().border
            })
            .bg(cx.theme().colors.list)
            .child(
                div()
                    .w(px(3.))
                    .h(px(36.))
                    .rounded(tokens::radius_xs())
                    .flex_shrink_0()
                    .bg(accent),
            )
            .child(self.render_connection_details(connection, is_open, is_startup, cx))
            .child(self.render_connection_actions(connection, is_open, is_startup, cx))
            .context_menu(move |mut menu, _, _| {
                for entry in &entries {
                    match entry {
                        MenuEntry::Separator => menu = menu.separator(),
                        MenuEntry::Item {
                            action,
                            label,
                            icon,
                            danger,
                            enabled,
                        } => {
                            let mut item = PopupMenuItem::new(*label);
                            if let Some(icon) = icon {
                                item = item.icon(*icon);
                            }
                            if *danger {
                                item = item.danger();
                            }
                            item = item.disabled(!*enabled);
                            let action = *action;
                            let connection = selected.clone();
                            let shell = shell.clone();
                            menu = menu.item(item.on_click(move |_, window, cx| {
                                let _ = shell.update(cx, |this, cx| {
                                    this.run_connection_menu_action(action, &connection, window, cx);
                                });
                            }));
                        }
                    }
                }
                menu
            })
            .into_any_element()
    }

    fn run_connection_menu_action(
        &mut self,
        action: ConnectionMenuAction,
        connection: &UiConnectionSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use ConnectionMenuAction as Action;

        match action {
            Action::Open | Action::GoTo => self.open_connection(connection.clone(), cx),
            Action::NewQuery => {
                if let Some(query) = self
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.connection.id == connection.id)
                    .map(|workspace| workspace.query.clone())
                {
                    self.select_workspace(&connection.id);
                    query.update(cx, |query, cx| query.open_sql("", window, cx));
                    self.show_section(WorkspaceSection::Query, cx);
                    cx.notify();
                }
            }
            Action::Disconnect => {
                if self
                    .workspaces
                    .iter()
                    .any(|workspace| workspace.connection.id == connection.id)
                {
                    self.select_workspace(&connection.id);
                    self.request_close_active_workspace(cx);
                    cx.notify();
                }
            }
            Action::Edit => self.open_edit_connection(connection.id.clone(), cx),
            Action::Duplicate => self.open_duplicate_connection(connection.id.clone(), cx),
            Action::TogglePin => self.toggle_pinned_default_connection(connection.id.clone(), cx),
            Action::CopyName => cx.write_to_clipboard(ClipboardItem::new_string(connection.name.clone())),
            Action::CopyUri => cx.write_to_clipboard(ClipboardItem::new_string(connection_uri(connection))),
            Action::Delete => self.request_delete_connection(connection.id.clone(), cx),
        }
    }

    fn render_connection_details(
        &self,
        connection: &UiConnectionSummary,
        is_open: bool,
        is_startup: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let driver_color = driver_accent_color(&connection.driver, cx.theme());
        let env_label = connection.environment.as_label();
        let env_color = environment_badge_color(env_label, cx.theme());
        let subtitle = if connection.driver.eq_ignore_ascii_case("sqlite") {
            connection.database.clone()
        } else {
            format!("{} · {}:{}", connection.database, connection.host, connection.port)
        };
        let mut title_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(tokens::text_body())
                    .child(Label::new(connection.name.clone())),
            )
            .when(connection.favorite, |this| {
                this.child(Icon::new(LucideIcon::Star).size(px(13.)).text_color(cx.theme().warning))
            })
            .child(render_pill(env_label, env_color, cx.theme().secondary))
            .when(is_startup, |this| {
                this.child(render_pill("Startup", cx.theme().primary, cx.theme().secondary))
            })
            .when(connection.readonly, |this| {
                this.child(render_pill(
                    "Read-only",
                    cx.theme().muted_foreground,
                    cx.theme().secondary,
                ))
            })
            .when(is_open, |this| {
                this.child(render_pill("Connected", cx.theme().success, cx.theme().list_active))
            });
        if let Some(group) = connection.group.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
            title_row = title_row.child(render_pill(group, cx.theme().muted_foreground, cx.theme().secondary));
        }
        for tag in connection
            .tags
            .iter()
            .map(String::as_str)
            .filter(|t| !t.trim().is_empty())
            .take(3)
        {
            title_row = title_row.child(render_pill(
                &format!("#{tag}"),
                cx.theme().muted_foreground,
                cx.theme().secondary,
            ));
        }

        div()
            .flex()
            .items_center()
            .gap_3()
            .min_w(px(0.))
            .flex_1()
            .child(render_driver_badge(&connection.driver, driver_color, cx))
            .child(
                div().flex().flex_col().gap_1().min_w(px(0.)).child(title_row).child(
                    div()
                        .text_size(tokens::text_caption())
                        .text_color(cx.theme().muted_foreground)
                        .truncate()
                        .child(Label::new(subtitle).text_color(cx.theme().muted_foreground)),
                ),
            )
            .into_any_element()
    }

    fn render_connection_actions(
        &self,
        connection: &UiConnectionSummary,
        is_open: bool,
        is_startup: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected_for_open = connection.clone();
        let edit_id = connection.id.clone();
        let duplicate_id = connection.id.clone();
        let pin_id = connection.id.clone();
        let pending_connect_id = self.pending_connect.as_ref().map(|(_, pending)| pending.id.as_str());
        let open_label = open_button_label(pending_connect_id, &connection.id, is_open);

        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_2()
            .child(
                Button::new(format!("pin-{}", connection.id))
                    .ghost()
                    .small()
                    .icon(LucideIcon::Pin)
                    .tooltip(if is_startup {
                        "Clear startup default"
                    } else {
                        "Pin as startup default"
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toggle_pinned_default_connection(pin_id.clone(), cx);
                    })),
            )
            .child(
                Button::new(format!("duplicate-{}", connection.id))
                    .ghost()
                    .small()
                    .icon(LucideIcon::Copy)
                    .tooltip("Duplicate connection")
                    .disabled(self.pending_editor_load_request.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_duplicate_connection(duplicate_id.clone(), cx);
                    })),
            )
            .child(
                Button::new(format!("open-{}", connection.id))
                    .primary()
                    .small()
                    .label(open_label)
                    .disabled(self.pending_connect.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_connection(selected_for_open.clone(), cx);
                    })),
            )
            .child(
                Button::new(format!("edit-{}", connection.id))
                    .secondary()
                    .small()
                    .label("Edit")
                    .disabled(self.pending_editor_load_request.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_edit_connection(edit_id.clone(), cx);
                    })),
            )
            .child(self.render_delete_action(&connection.id, cx))
            .into_any_element()
    }

    pub(super) fn render_connections(&self, status: String, cx: &mut Context<Self>) -> AnyElement {
        let has_connections = self.connections.as_ref().is_some_and(|list| !list.is_empty());
        let rows = self.render_filtered_connection_rows(cx);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .gap_4()
            .child(self.render_connection_header(cx))
            .when(has_connections, |this| {
                this.child(self.render_connection_filter_bar(status.clone(), cx))
            })
            .when_some(self.error.as_ref(), |this, error| {
                this.child(render_banner_error(error, cx))
            })
            .when_some(self.delete.error.as_ref(), |this, error| {
                this.child(render_banner_error(error, cx))
            })
            .when(self.connections.as_ref().is_some_and(Vec::is_empty), |this| {
                this.child(self.render_empty_connections(cx))
            })
            .child(rows)
            .into_any_element()
    }

    fn render_filtered_connection_rows(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(connections) = &self.connections else {
            return div().flex_1().into_any_element();
        };
        if connections.is_empty() {
            return div().into_any_element();
        }
        let mut filtered: Vec<&UiConnectionSummary> = connections
            .iter()
            .filter(|connection| self.connection_matches_filter(connection, cx))
            .collect();
        filtered.sort_by(|a, b| {
            b.favorite
                .cmp(&a.favorite)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        if filtered.is_empty() {
            return self.render_empty_filtered_connections(cx);
        }
        let mut rows = div().flex().flex_col().w_full().gap_2p5().pb_2();
        for connection in filtered {
            rows = rows.child(self.render_connection_row(connection, cx));
        }
        div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .overflow_y_scrollbar()
            .child(rows)
            .into_any_element()
    }

    fn render_empty_filtered_connections(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .p_6()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .flex()
            .items_center()
            .justify_between()
            .child(Label::new("No connections match the current filter.").text_color(cx.theme().muted_foreground))
            .child(
                Button::new("clear-connection-filters")
                    .secondary()
                    .small()
                    .label("Clear filters")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.connection_filter.driver = None;
                        this.connection_filter.environment = None;
                        this.connection_filter.favorites_only = false;
                        if let Some((input, _)) = &this.connection_filter.search {
                            input.update(cx, |input, cx| input.set_value("", window, cx));
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn render_connection_filter_bar(&self, status: String, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .when_some(self.connection_filter.search.as_ref(), |this, (input, _)| {
                        this.child(div().flex_1().max_w(px(360.)).child(Input::new(input)))
                    })
                    .child(
                        div()
                            .text_size(tokens::text_caption())
                            .text_color(cx.theme().muted_foreground)
                            .child(
                                Label::new(self.displayed_connection_status(status))
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    ),
            )
            .child(self.render_filter_chips(cx))
            .into_any_element()
    }

    fn render_filter_chips(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div().flex().flex_wrap().items_center().gap_1p5();
        for (key, label) in DRIVER_FILTERS {
            let selected = self.connection_filter.driver == Some(key);
            row = row.child(
                Button::new(format!("filter-driver-{key}"))
                    .xsmall()
                    .when(selected, |b| b.primary())
                    .when(!selected, |b| b.secondary())
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.connection_filter.driver = if selected { None } else { Some(key) };
                        cx.notify();
                    })),
            );
        }
        row = row.child(div().w(px(1.)).h(px(14.)).mx_1().bg(cx.theme().border));
        for env in ENV_FILTERS {
            let selected = self.connection_filter.environment == Some(env);
            row = row.child(
                Button::new(format!("filter-env-{}", env.to_ascii_lowercase()))
                    .xsmall()
                    .when(selected, |b| b.primary())
                    .when(!selected, |b| b.secondary())
                    .label(env)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.connection_filter.environment = if selected { None } else { Some(env) };
                        cx.notify();
                    })),
            );
        }
        row = row.child(div().w(px(1.)).h(px(14.)).mx_1().bg(cx.theme().border));
        let fav_selected = self.connection_filter.favorites_only;
        row = row.child(
            Button::new("filter-favorites-only")
                .xsmall()
                .when(fav_selected, |b| b.primary())
                .when(!fav_selected, |b| b.secondary())
                .icon(LucideIcon::Star)
                .label("Favorites")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.connection_filter.favorites_only = !this.connection_filter.favorites_only;
                    cx.notify();
                })),
        );
        row.into_any_element()
    }

    fn render_empty_connections(&self, cx: &mut Context<Self>) -> AnyElement {
        Empty::new()
            .min_h(px(220.))
            .header(
                EmptyHeader::new()
                    .media(
                        EmptyMedia::new().with_variant(EmptyMediaVariant::Icon).child(
                            Icon::new(IconName::HardDrive)
                                .size(px(20.))
                                .text_color(cx.theme().muted_foreground),
                        ),
                    )
                    .title(EmptyTitle::new().child(Label::new("No saved connections yet")))
                    .description(
                        EmptyDescription::new()
                            .child(Label::new("Add a database connection to browse tables and run SQL.")),
                    ),
            )
            .child(
                Button::new("empty-new-connection")
                    .primary()
                    .label("New connection")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_new_connection(window, cx);
                    })),
            )
            .into_any_element()
    }

    fn render_connection_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let title_col = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(tokens::text_page_title())
                    .child(Label::new(tr("gpui.connections_title"))),
            )
            .child(
                div()
                    .text_size(tokens::text_ui())
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new(tr("gpui.connections_subtitle")).text_color(cx.theme().muted_foreground)),
            );

        let actions = self.render_connection_header_actions(cx);

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .child(title_col)
            .child(actions)
            .into_any_element()
    }

    fn render_connection_header_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        let palette_label = if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl+K" };
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("hub-command-palette")
                    .secondary()
                    .xsmall()
                    .icon(LucideIcon::Search)
                    .label(palette_label)
                    .tooltip("Command Palette")
                    .on_click(cx.listener(|this, _, window, cx| this.open_command_palette(window, cx))),
            )
            .child(self.render_theme_toggle_button("toggle-theme", cx))
            .child(self.render_notifications_bell("hub-notifications-bell", cx))
            .child(
                Button::new("hub-open-settings")
                    .ghost()
                    .xsmall()
                    .icon(LucideIcon::Settings)
                    .tooltip(tr("app.settings"))
                    .on_click(cx.listener(|this, _, _, cx| this.open_hub_settings(cx))),
            )
            .child(self.render_connection_primary_actions(cx))
            .into_any_element()
    }

    fn render_connection_primary_actions(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("reload-connections")
                    .secondary()
                    .small()
                    .icon(LucideIcon::RefreshCw)
                    .label(tr("gpui.connections_reload"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.reload_connections();
                        cx.notify();
                    })),
            )
            .when(!self.connections.as_ref().is_some_and(Vec::is_empty), |actions| {
                actions.child(
                    Button::new("new-connection")
                        .primary()
                        .small()
                        .icon(LucideIcon::Plus)
                        .label(tr("gpui.connections_new"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_new_connection(window, cx))),
                )
            })
            .into_any_element()
    }

    fn displayed_connection_status(&self, status: String) -> String {
        self.pending_connect
            .as_ref()
            .map_or(status, |(_, connection)| format!("Connecting to {}…", connection.name))
    }
}

fn render_driver_badge(driver: &str, color: gpui_kit::Hsla, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .w(px(44.))
        .h(px(36.))
        .rounded(cx.theme().radius)
        .bg(cx.theme().secondary)
        .border_1()
        .border_color(cx.theme().border)
        .flex()
        .items_center()
        .justify_center()
        .text_size(tokens::text_badge())
        .text_color(color)
        .child(driver_short_tag(driver))
        .into_any_element()
}

fn render_pill(label: &str, text_color: gpui_kit::Hsla, bg: gpui_kit::Hsla) -> AnyElement {
    div()
        .px_2()
        .py_0p5()
        .rounded(tokens::radius_xs())
        .bg(bg)
        .text_size(tokens::text_badge())
        .text_color(text_color)
        .child(label.to_owned())
        .into_any_element()
}

fn render_banner_error(error: &str, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .px_3()
        .py_2()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().danger)
        .text_size(tokens::text_ui())
        .text_color(cx.theme().danger)
        .child(Label::new(error.to_owned()).text_color(cx.theme().danger))
        .into_any_element()
}

fn driver_matches(raw: &str, filter: &str) -> bool {
    let normalized = raw.trim().to_ascii_lowercase();
    match filter {
        "postgres" => matches!(normalized.as_str(), "postgres" | "postgresql"),
        "sqlite" => matches!(normalized.as_str(), "sqlite" | "sqlite3"),
        "sqlserver" => matches!(normalized.as_str(), "sql server" | "sqlserver"),
        other => normalized == other,
    }
}
