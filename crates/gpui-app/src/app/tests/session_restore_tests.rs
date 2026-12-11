use super::*;

fn sample_session() -> WorkspaceSession {
    WorkspaceSession::new(
        vec!["conn-a".to_owned(), "conn-deleted".to_owned(), "conn-b".to_owned()],
        Some("conn-deleted".to_owned()),
        vec![
            SavedConnectionWorkspace {
                connection_id: "conn-a".to_owned(),
                active_section: "query".to_owned(),
                active_tab_index: 1,
                tabs: vec![
                    SavedQueryTab {
                        id: "q1".to_owned(),
                        title: "Query 1".to_owned(),
                        sql: "SELECT 1;".to_owned(),
                        selected_schema: Some("public".to_owned()),
                        file_path: None,
                        query_row_limit: Some(500),
                    },
                    SavedQueryTab {
                        id: "q2".to_owned(),
                        title: "Users".to_owned(),
                        sql: "SELECT * FROM users;".to_owned(),
                        selected_schema: Some("app".to_owned()),
                        file_path: None,
                        query_row_limit: None,
                    },
                ],
                sidebar_collapsed: true,
                sidebar_width: Some(290.0),
            },
            SavedConnectionWorkspace {
                connection_id: "conn-deleted".to_owned(),
                active_section: "tasks".to_owned(),
                active_tab_index: 0,
                tabs: Vec::new(),
                sidebar_collapsed: false,
                sidebar_width: None,
            },
        ],
    )
}

#[test]
fn round_trips_session_atomically() {
    let dir = std::env::temp_dir().join(format!("dbpro-session-test-{}", uuid::Uuid::new_v4()));
    let path = session_file_path(&dir);
    let session = sample_session();
    save_session_atomic(&path, &session).expect("save");
    let loaded = load_session(&path).expect("load");
    assert_eq!(loaded, session);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn filter_available_ignores_deleted_connections_and_falls_back_active() {
    let session = sample_session();
    let filtered = session.filter_available(&["conn-a", "conn-b"]).expect("surviving");
    assert_eq!(filtered.open_connection_ids, vec!["conn-a", "conn-b"]);
    assert_eq!(filtered.active_connection_id.as_deref(), Some("conn-a"));
    assert_eq!(filtered.workspaces.len(), 1);
    assert_eq!(filtered.workspaces[0].tabs.len(), 2);
    assert!(filtered.workspaces[0].sidebar_collapsed);
    assert_eq!(filtered.workspaces[0].sidebar_width, Some(290.0));

    assert!(session.filter_available(&["other"]).is_none());
}

#[test]
fn section_slugs_round_trip() {
    for section in WorkspaceSection::ALL {
        let slug = section_to_slug(section);
        assert_eq!(section_from_slug(slug), section);
    }
    assert_eq!(section_from_slug("unknown"), WorkspaceSection::Query);
}

#[test]
fn finalize_session_restore_clears_state_when_pending_reconnect_drains_on_failure() {
    use crate::app::workspace::{
        can_record_session_snapshot, finalize_session_restore_state, should_pump_reconnect_on_failure,
    };

    let session = WorkspaceSession::new(
        vec!["conn-a".to_owned(), "conn-b".to_owned()],
        Some("conn-a".to_owned()),
        Vec::new(),
    );
    let mut restoring_session = Some(session);
    // Simulate popping the final connection ID before calling open_connection(), then failing to connect.
    let pending_reconnect_ids: Vec<String> = Vec::new();

    assert!(!can_record_session_snapshot(
        None,
        restoring_session.as_ref(),
        &pending_reconnect_ids
    ));
    assert!(should_pump_reconnect_on_failure(restoring_session.as_ref()));

    let active = finalize_session_restore_state(&mut restoring_session);
    assert_eq!(active.as_deref(), Some("conn-a"));
    assert!(restoring_session.is_none());
    assert!(can_record_session_snapshot(
        None,
        restoring_session.as_ref(),
        &pending_reconnect_ids
    ));
}
