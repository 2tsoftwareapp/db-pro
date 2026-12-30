//! Left column of the dialog: the searchable list of bundled drivers.

use db_pro_protocol::UiDriver;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::component::{
    input::Input, scroll::ScrollableElement as _, ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{
    div, AnyElement, Context, InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

use crate::app::theme::{driver_accent_color, driver_short_tag, surface_lowest};
use crate::app::{tokens, MigrationShell};
use crate::connection_editor::{ConnectionEditor, DriverGroup};

use super::parts::{tile, TileKind};

pub(in crate::app) const DIALOG_DRIVERS: [(&str, UiDriver); 7] = [
    ("PostgreSQL", UiDriver::Postgres),
    ("MySQL / MariaDB", UiDriver::Mysql),
    ("SQLite", UiDriver::Sqlite),
    ("Microsoft SQL Server", UiDriver::SqlServer),
    ("Oracle", UiDriver::Oracle),
    ("MongoDB", UiDriver::MongoDb),
    ("DuckDB", UiDriver::DuckDb),
];

const GROUPS: [(DriverGroup, &str); 3] = [
    (DriverGroup::All, "All"),
    (DriverGroup::Sql, "SQL"),
    (DriverGroup::NoSql, "NoSQL"),
];

pub(super) fn driver_key(driver: UiDriver) -> &'static str {
    match driver {
        UiDriver::Postgres => "postgres",
        UiDriver::Mysql => "mysql",
        UiDriver::SqlServer => "sqlserver",
        UiDriver::Sqlite => "sqlite",
        UiDriver::Oracle => "oracle",
        UiDriver::MongoDb => "mongodb",
        UiDriver::DuckDb => "duckdb",
    }
}

/// Drivers of `group` whose name contains `query`, ignoring case.
pub(super) fn matching_drivers(group: DriverGroup, query: &str) -> Vec<(&'static str, UiDriver)> {
    let query = query.trim().to_ascii_lowercase();
    DIALOG_DRIVERS
        .into_iter()
        .filter(|(label, driver)| {
            let in_group = match group {
                DriverGroup::All => true,
                DriverGroup::Sql => !driver.is_nosql(),
                DriverGroup::NoSql => driver.is_nosql(),
            };
            in_group && label.to_ascii_lowercase().contains(&query)
        })
        .collect()
}

/// `matching_drivers` reordered into the SQL-then-NoSQL groups
/// `render_driver_groups` renders, so the keyboard cursor (measured over this
/// same order) can never desync from what is on screen, even if a future NoSQL
/// driver is added or reordered.
pub(super) fn grouped_matching_drivers(group: DriverGroup, query: &str) -> Vec<(&'static str, UiDriver)> {
    let (mut sql, nosql): (Vec<_>, Vec<_>) = matching_drivers(group, query)
        .into_iter()
        .partition(|(_, driver)| !driver.is_nosql());
    sql.extend(nosql);
    sql
}

impl MigrationShell {
    pub(super) fn render_driver_catalog(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let query = editor.driver_filter_input.read(cx).value().to_string();
        // Cursor position is measured over this same grouped order, so it always
        // lines up with the rows `render_driver_groups` renders below.
        let drivers = grouped_matching_drivers(editor.driver_group, &query);
        let driver_count = drivers.len();
        let cursor = (driver_count > 0).then(|| editor.catalog_cursor.min(driver_count - 1));
        let list = render_driver_groups(drivers, editor.template.driver, cursor, cx);
        div()
            .id("driver-catalog")
            .w(tokens::dialog_catalog_width())
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(surface_lowest(cx.theme()))
            .border_r_1()
            .border_color(cx.theme().border)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                this.handle_catalog_key(event, driver_count, window, cx);
            }))
            .child(self.render_catalog_search(editor, cx))
            .child(div().flex_1().min_h_0().overflow_y_scrollbar().child(list))
            .into_any_element()
    }

    /// Up/Down moves the highlighted catalog row, Enter switches to it — the
    /// same keys the command palette's search uses to pick a result.
    fn handle_catalog_key(
        &mut self,
        event: &KeyDownEvent,
        driver_count: usize,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let Some(editor) = &mut self.editor else {
            return;
        };
        match key {
            "down" => {
                editor.move_catalog_cursor(1, driver_count);
                cx.notify();
            }
            "up" => {
                editor.move_catalog_cursor(-1, driver_count);
                cx.notify();
            }
            "enter" => {
                let query = editor.driver_filter_input.read(cx).value().to_string();
                let drivers = grouped_matching_drivers(editor.driver_group, &query);
                // Clamp the same way render_driver_catalog does: a search typed
                // after the last Up/Down can leave catalog_cursor past the end
                // of this narrower list, and Enter should still pick the row
                // that is actually highlighted rather than silently no-op.
                let index = (!drivers.is_empty()).then(|| editor.catalog_cursor.min(drivers.len() - 1));
                if let Some(&(_, driver)) = index.and_then(|index| drivers.get(index)) {
                    editor.switch_driver(driver, window, cx);
                    cx.notify();
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn render_catalog_search(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut chips = div().flex().flex_wrap().gap_1p5();
        for (group, label) in GROUPS {
            chips = chips.child(group_chip(group, label, editor.driver_group == group, cx));
        }
        div()
            .flex()
            .flex_col()
            .gap_2()
            .px_4()
            .pt_4()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Input::new(&editor.driver_filter_input)
                    .prefix(Icon::new(LucideIcon::Search).small())
                    .h_9()
                    .rounded(cx.theme().radius_lg)
                    .bg(cx.theme().secondary)
                    .text_size(tokens::welcome_ui()),
            )
            .child(chips)
            .into_any_element()
    }
}

fn group_chip(group: DriverGroup, label: &'static str, active: bool, cx: &mut Context<MigrationShell>) -> AnyElement {
    let info = cx.theme().info;
    div()
        .id(label)
        .px_2()
        .py_0p5()
        .rounded(cx.theme().radius)
        .border_1()
        .cursor_pointer()
        .text_size(tokens::welcome_caption())
        .line_height(tokens::dialog_line_label())
        .font_medium()
        .when(active, |chip| {
            chip.bg(info.opacity(0.15))
                .border_color(info.opacity(0.3))
                .text_color(info)
        })
        .when(!active, |chip| {
            chip.bg(cx.theme().secondary)
                .border_color(cx.theme().border)
                .text_color(cx.theme().muted_foreground)
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(editor) = &mut this.editor {
                editor.driver_group = group;
                editor.catalog_cursor = 0;
            }
            cx.notify();
        }))
        .child(if group == DriverGroup::All {
            format!("{label} {}", DIALOG_DRIVERS.len())
        } else {
            label.to_owned()
        })
        .into_any_element()
}

pub(super) fn driver_icon(driver: UiDriver) -> LucideIcon {
    match driver {
        UiDriver::Postgres => LucideIcon::Rows3,
        UiDriver::Mysql | UiDriver::SqlServer => LucideIcon::Server,
        UiDriver::Sqlite | UiDriver::Oracle | UiDriver::DuckDb => LucideIcon::Database,
        UiDriver::MongoDb => LucideIcon::Leaf,
    }
}

/// Builds the SQL/NoSQL sections of the catalog list, numbering rows in the
/// same flat order `handle_catalog_key` uses so the keyboard cursor lines up
/// with whatever is actually rendered.
/// `drivers` must already be in `grouped_matching_drivers` order — SQL rows
/// first, then NoSQL — so `row_index` here lines up with the keyboard cursor.
fn render_driver_groups(
    drivers: Vec<(&'static str, UiDriver)>,
    active_driver: UiDriver,
    cursor: Option<usize>,
    cx: &mut Context<MigrationShell>,
) -> AnyElement {
    let (sql, nosql): (Vec<_>, Vec<_>) = drivers.into_iter().partition(|(_, d)| !d.is_nosql());
    let mut list = div().flex().flex_col().gap_4().px_4().pt_2().pb_4();
    let mut row_index = 0usize;
    for (title, rows) in [("SQL DATABASES", sql), ("DOCUMENT & NOSQL", nosql)] {
        if rows.is_empty() {
            continue;
        }
        let mut group = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(group_heading(title, rows.len(), cx));
        for (label, driver) in rows {
            let highlighted = cursor == Some(row_index);
            group = group.child(driver_row(
                label,
                driver,
                active_driver == driver,
                highlighted,
                row_index,
                cx,
            ));
            row_index += 1;
        }
        list = list.child(group);
    }
    list.into_any_element()
}

fn group_heading(title: &'static str, count: usize, cx: &Context<MigrationShell>) -> AnyElement {
    div()
        .flex()
        .justify_between()
        .px_1()
        .text_size(tokens::welcome_caption())
        .line_height(tokens::dialog_line_caption())
        .text_color(cx.theme().muted_foreground)
        .child(div().font_medium().child(title))
        .child(count.to_string())
        .into_any_element()
}

fn driver_row(
    label: &'static str,
    driver: UiDriver,
    selected: bool,
    highlighted: bool,
    row_index: usize,
    cx: &mut Context<MigrationShell>,
) -> AnyElement {
    let accent = driver_accent_color(driver_key(driver), cx.theme());
    div()
        .id(driver_key(driver))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_2()
        .rounded(cx.theme().radius_lg)
        .cursor_pointer()
        .line_height(tokens::dialog_line_body())
        .when(selected, |row| {
            row.py(tokens::dialog_row_padding())
                .border_1()
                .bg(cx.theme().info.opacity(0.15))
                .border_color(cx.theme().info.opacity(0.3))
        })
        .when(!selected, |row| {
            row.py_1p5()
                .text_color(cx.theme().muted_foreground)
                .hover(|row| row.bg(cx.theme().secondary))
        })
        // The keyboard cursor gets its own faint ring so it reads as "where Enter
        // will go" without being confused with the actually selected driver.
        .when(highlighted && !selected, |row| {
            row.border_1().border_color(cx.theme().muted_foreground.opacity(0.4))
        })
        .on_click(cx.listener(move |this, _, window, cx| {
            if let Some(editor) = &mut this.editor {
                editor.switch_driver(driver, window, cx);
                // Keep the keyboard cursor in step with the mouse: otherwise
                // Up/Down after a click would jump from wherever it last was,
                // not from the row the user just picked.
                editor.catalog_cursor = row_index;
            }
            cx.notify();
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(tile(driver_icon(driver), accent, TileKind::Row, cx))
                .child(
                    div()
                        .truncate()
                        .text_size(tokens::welcome_ui())
                        .when(selected, |name| name.font_semibold())
                        .child(label),
                ),
        )
        .child(
            div()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(tokens::welcome_caption())
                .text_color(if selected {
                    cx.theme().info
                } else {
                    cx.theme().muted_foreground
                })
                .child(driver_short_tag(driver_key(driver))),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/catalog_tests.rs"]
mod tests;
