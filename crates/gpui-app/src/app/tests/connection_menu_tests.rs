use super::*;
use db_pro_protocol::UiSslMode;

fn state(is_open: bool) -> ConnectionMenuState {
    ConnectionMenuState {
        is_open,
        is_pinned: false,
        busy: false,
    }
}

fn actions(entries: &[MenuEntry]) -> Vec<ConnectionMenuAction> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item { action, .. } => Some(*action),
            MenuEntry::Separator => None,
        })
        .collect()
}

fn summary(driver: &str) -> UiConnectionSummary {
    UiConnectionSummary {
        id: "connection-1".into(),
        name: "Analytics".into(),
        host: "db.example.com".into(),
        port: 5432,
        database: "reports".into(),
        username: "alice".into(),
        driver: driver.into(),
        ssl_mode: UiSslMode::Require,
        readonly: false,
        create_if_missing: false,
        mongo_uri: None,
        tags: vec![],
        group: None,
        favorite: false,
        environment: Default::default(),
    }
}

#[test]
fn closed_connection_actions_are_ordered() {
    let entries = connection_menu_entries(state(false));
    assert_eq!(
        actions(&entries),
        [
            ConnectionMenuAction::Open,
            ConnectionMenuAction::Edit,
            ConnectionMenuAction::Duplicate,
            ConnectionMenuAction::TogglePin,
            ConnectionMenuAction::CopyName,
            ConnectionMenuAction::CopyUri,
            ConnectionMenuAction::Delete,
        ]
    );
}

#[test]
fn open_connection_has_session_group_and_clean_separators() {
    let entries = connection_menu_entries(state(true));
    assert_eq!(
        actions(&entries),
        [
            ConnectionMenuAction::GoTo,
            ConnectionMenuAction::NewQuery,
            ConnectionMenuAction::Disconnect,
            ConnectionMenuAction::Edit,
            ConnectionMenuAction::Duplicate,
            ConnectionMenuAction::TogglePin,
            ConnectionMenuAction::CopyName,
            ConnectionMenuAction::CopyUri,
            ConnectionMenuAction::Delete,
        ]
    );
    assert!(matches!(entries[2], MenuEntry::Separator));
    assert!(matches!(entries[4], MenuEntry::Separator));
    assert!(matches!(entries[10], MenuEntry::Separator));
    for entry in [entries.first(), entries.last()] {
        assert!(!matches!(entry, Some(MenuEntry::Separator)));
    }
    assert!(!entries
        .windows(2)
        .any(|pair| matches!(pair, [MenuEntry::Separator, MenuEntry::Separator])));
}

#[test]
fn delete_is_last_and_only_danger_item() {
    for is_open in [false, true] {
        let entries = connection_menu_entries(state(is_open));
        assert!(matches!(
            entries.last(),
            Some(MenuEntry::Item {
                action: ConnectionMenuAction::Delete,
                danger: true,
                ..
            })
        ));
        assert_eq!(
            entries
                .iter()
                .filter(|entry| matches!(entry, MenuEntry::Item { danger: true, .. }))
                .count(),
            1
        );
    }
}

#[test]
fn labels_are_short_and_unique() {
    for is_open in [false, true] {
        let mut labels = std::collections::HashSet::new();
        for entry in connection_menu_entries(state(is_open)) {
            if let MenuEntry::Item { label, .. } = entry {
                assert!(label.chars().count() <= 14, "{label}");
                assert!(label.split_whitespace().count() <= 2, "{label}");
                assert!(labels.insert(label), "{label}");
            }
        }
    }
}

#[test]
fn pin_label_tracks_state() {
    let label = |is_pinned| {
        connection_menu_entries(ConnectionMenuState {
            is_pinned,
            ..state(false)
        })
        .into_iter()
        .find_map(|entry| match entry {
            MenuEntry::Item {
                action: ConnectionMenuAction::TogglePin,
                label,
                ..
            } => Some(label),
            _ => None,
        })
        .unwrap()
    };
    assert_eq!(label(false), "Pin Startup");
    assert_eq!(label(true), "Unpin Startup");
}

#[test]
fn uri_uses_only_public_connection_fields() {
    let postgres = summary("PostgreSQL");
    assert_eq!(
        connection_uri(&postgres),
        "postgres://alice@db.example.com:5432/reports"
    );

    let mut oracle = summary("Oracle");
    oracle.port = 1521;
    oracle.database = "XE".into();
    assert_eq!(connection_uri(&oracle), "oracle://alice@db.example.com:1521/XE");

    let mut sqlite = summary("SQLite");
    sqlite.database = "/home/alice/data.sqlite".into();
    assert_eq!(connection_uri(&sqlite), "/home/alice/data.sqlite");

    // Runtime summaries carry display names; the scheme must still be the URI form.
    assert_eq!(
        connection_uri(&summary("SQL Server")),
        "sqlserver://alice@db.example.com:5432/reports"
    );

    for uri in [
        connection_uri(&postgres),
        connection_uri(&oracle),
        connection_uri(&sqlite),
    ] {
        assert!(!uri.contains("s3cret"));
        assert!(!uri.contains("password="));
    }
}

fn enabled_of(entries: &[MenuEntry], wanted: ConnectionMenuAction) -> bool {
    entries
        .iter()
        .find_map(|entry| match entry {
            MenuEntry::Item { action, enabled, .. } if *action == wanted => Some(*enabled),
            _ => None,
        })
        .expect("action must be listed")
}

/// Regression: a connect pending on one card used to strip Edit/Delete/Disconnect from every
/// other card's menu. Busy now only disables mutating entries; the menu keeps its shape.
#[test]
fn busy_state_disables_mutating_actions_without_changing_the_menu() {
    use ConnectionMenuAction as Action;
    for is_open in [false, true] {
        let idle = connection_menu_entries(state(is_open));
        let busy = connection_menu_entries(ConnectionMenuState {
            busy: true,
            ..state(is_open)
        });
        assert_eq!(actions(&idle), actions(&busy), "busy must not add or remove entries");

        let mutating: &[Action] = if is_open {
            &[
                Action::GoTo,
                Action::NewQuery,
                Action::Disconnect,
                Action::Edit,
                Action::Duplicate,
                Action::Delete,
            ]
        } else {
            &[Action::Open, Action::Edit, Action::Duplicate, Action::Delete]
        };
        for action in mutating {
            assert!(enabled_of(&idle, *action), "{action:?} must be enabled when idle");
            assert!(!enabled_of(&busy, *action), "{action:?} must be disabled while busy");
        }
        for action in [Action::TogglePin, Action::CopyName, Action::CopyUri] {
            assert!(enabled_of(&busy, action), "{action:?} stays available while busy");
        }
    }
}

/// Regression: every card showed "Connecting…" while any single connection was connecting.
#[test]
fn only_the_connecting_card_shows_connecting() {
    assert_eq!(open_button_label(Some("na21"), "na21", false), "Connecting…");
    assert_eq!(open_button_label(Some("na21"), "sample", false), "Open");
    assert_eq!(open_button_label(Some("na21"), "staging", true), "Switch");
    assert_eq!(open_button_label(None, "na21", false), "Open");
    assert_eq!(open_button_label(None, "na21", true), "Switch");
}
