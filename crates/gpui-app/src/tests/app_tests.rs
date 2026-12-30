use super::{draft_from_file, draft_from_uri, UiConnectionDraft};

fn draft(url: &str) -> UiConnectionDraft {
    draft_from_uri(crate::connection_editor::parse_connection_uri(url).expect("parsable URL"))
}

#[test]
fn quick_connect_url_fills_a_server_draft_without_tls_by_default() {
    let draft = draft("postgres://alice:test-only@db.example.test:5433/shop");

    assert_eq!(draft.driver, db_pro_protocol::UiDriver::Postgres);
    assert_eq!((draft.host.as_str(), draft.port.as_str()), ("db.example.test", "5433"));
    assert_eq!((draft.database.as_str(), draft.username.as_str()), ("shop", "alice"));
    assert_eq!(draft.password, "test-only");
    assert_eq!(draft.ssl_mode, db_pro_protocol::UiSslMode::Disable);
    assert!(!draft.create_if_missing);
}

#[test]
fn quick_connect_url_fills_a_sqlite_draft_without_tls() {
    let draft = draft("sqlite:///tmp/shop.db");

    assert_eq!(draft.driver, db_pro_protocol::UiDriver::Sqlite);
    assert_eq!(draft.database, "/tmp/shop.db");
    assert_eq!(draft.ssl_mode, db_pro_protocol::UiSslMode::Disable);
    assert!(draft.create_if_missing);
}

#[test]
fn opening_a_local_file_fills_a_sqlite_draft_that_never_creates_the_file() {
    let draft = draft_from_file(std::path::Path::new("/tmp/my shop.db"));

    assert_eq!(draft.driver, db_pro_protocol::UiDriver::Sqlite);
    assert_eq!(
        (draft.name.as_str(), draft.database.as_str()),
        ("my shop", "/tmp/my shop.db")
    );
    assert!(!draft.create_if_missing);
}
