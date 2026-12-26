use db_pro_core::domain::connection::DriverType;
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::assets::IconName;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConnectionMenuAction {
    Open,
    GoTo,
    NewQuery,
    Disconnect,
    Edit,
    Duplicate,
    TogglePin,
    CopyName,
    CopyUri,
    Delete,
}

#[derive(Clone, Copy)]
pub(super) struct ConnectionMenuState {
    pub(super) is_open: bool,
    pub(super) is_pinned: bool,
    pub(super) busy: bool,
}

#[derive(Clone, Debug)]
pub(super) enum MenuEntry {
    Separator,
    Item {
        action: ConnectionMenuAction,
        label: &'static str,
        icon: Option<IconName>,
        danger: bool,
        enabled: bool,
    },
}

/// `busy` is shell-wide (one connect/disconnect/delete/editor load at a time), so it disables
/// entries instead of removing them: a pending action on one card must not change the shape
/// of every other card's menu.
pub(super) fn connection_menu_entries(state: ConnectionMenuState) -> Vec<MenuEntry> {
    use ConnectionMenuAction as Action;
    use MenuEntry::Separator;

    let idle = !state.busy;
    let item = |action, label, icon, enabled| MenuEntry::Item {
        action,
        label,
        icon,
        danger: false,
        enabled,
    };

    let mut entries = Vec::new();
    if state.is_open {
        entries.push(item(Action::GoTo, "Go to", Some(IconName::FolderOpen), idle));
        entries.push(item(Action::NewQuery, "New Query", Some(IconName::Plus), idle));
        entries.push(Separator);
        entries.push(item(Action::Disconnect, "Disconnect", Some(IconName::Plug), idle));
    } else {
        entries.push(item(Action::Open, "Open", Some(IconName::FolderOpen), idle));
    }
    entries.push(Separator);
    entries.push(item(Action::Edit, "Edit…", None, idle));
    entries.push(item(Action::Duplicate, "Duplicate", Some(IconName::Copy), idle));
    let pin_label = if state.is_pinned {
        "Unpin Startup"
    } else {
        "Pin Startup"
    };
    entries.push(item(Action::TogglePin, pin_label, Some(IconName::Pin), true));
    entries.push(item(Action::CopyName, "Copy Name", Some(IconName::Copy), true));
    entries.push(item(Action::CopyUri, "Copy URI", Some(IconName::Link2), true));
    entries.push(Separator);
    entries.push(MenuEntry::Item {
        action: Action::Delete,
        label: "Delete",
        icon: None,
        danger: true,
        enabled: idle,
    });
    entries
}

/// Label of a card's primary button. Only one connect runs at a time, so the pending connect
/// belongs to exactly one card: the others keep their own label (their button is disabled).
#[allow(dead_code)]
pub(super) fn open_button_label(pending_connect_id: Option<&str>, row_id: &str, is_open: bool) -> &'static str {
    if pending_connect_id == Some(row_id) {
        "Connecting…"
    } else if is_open {
        "Switch"
    } else {
        "Open"
    }
}

/// `summary.driver` carries the display name ("PostgreSQL", "SQL Server"), so the URI scheme
/// comes from the parsed driver type, never from the label.
pub(super) fn connection_uri(summary: &UiConnectionSummary) -> String {
    let scheme = match DriverType::from_name(&summary.driver) {
        Some(DriverType::SQLite | DriverType::DuckDb) => return summary.database.clone(),
        Some(DriverType::Postgres) => "postgres",
        Some(DriverType::Mysql) => "mysql",
        Some(DriverType::SqlServer) => "sqlserver",
        Some(DriverType::Oracle) => "oracle",
        Some(DriverType::MongoDb) => return summary.mongo_uri.clone().unwrap_or_default(),
        None => {
            return format!(
                "{}@{}:{}/{}",
                summary.username, summary.host, summary.port, summary.database
            )
        }
    };
    format!(
        "{scheme}://{}@{}:{}/{}",
        summary.username, summary.host, summary.port, summary.database
    )
}

#[cfg(test)]
#[path = "tests/connection_menu_tests.rs"]
mod tests;
