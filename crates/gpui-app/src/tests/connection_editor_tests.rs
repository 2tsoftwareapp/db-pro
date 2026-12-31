use db_pro_protocol::{UiConnectionDraft, UiDriver, UiSslMode};

use super::{
    apply_parsed_uri_to_draft, clamp_catalog_cursor, default_port_for_driver, driver_category_changed,
    format_connection_url_preview, parse_connection_uri, ConnectionColorTag, FieldKey,
};

#[test]
fn switching_driver_categories_clears_database_but_same_category_keeps_it() {
    for server in [
        UiDriver::Postgres,
        UiDriver::Mysql,
        UiDriver::SqlServer,
        UiDriver::Oracle,
        UiDriver::MongoDb,
    ] {
        assert!(driver_category_changed(server, UiDriver::Sqlite));
        assert!(driver_category_changed(UiDriver::DuckDb, server));
        assert!(!driver_category_changed(UiDriver::Postgres, server));
        assert!(!driver_category_changed(server, server));
    }
    assert!(!driver_category_changed(UiDriver::Sqlite, UiDriver::DuckDb));
    assert!(!driver_category_changed(UiDriver::DuckDb, UiDriver::Sqlite));
    assert!(!driver_category_changed(UiDriver::Sqlite, UiDriver::Sqlite));
    assert!(!driver_category_changed(UiDriver::DuckDb, UiDriver::DuckDb));
}

#[test]
fn only_password_hint_depends_on_editing_a_saved_connection() {
    assert_eq!(FieldKey::Password.placeholder(false), "Password");
    assert_eq!(FieldKey::Password.placeholder(true), "Unchanged if blank");
    for key in FieldKey::ALL {
        if key != FieldKey::Password {
            assert_eq!(key.placeholder(false), key.placeholder(true));
        }
    }
}

#[test]
fn swatch_labels_include_the_clear_choice() {
    assert_eq!(
        ConnectionColorTag::ALL.map(ConnectionColorTag::label),
        ["No colour", "Blue", "Green", "Amber", "Red", "Purple", "Teal"]
    );
}

#[test]
fn catalog_cursor_moves_within_bounds_and_saturates() {
    // Normal movement inside a 6-row list.
    assert_eq!(clamp_catalog_cursor(0, 1, 6), 1);
    assert_eq!(clamp_catalog_cursor(2, -1, 6), 1);
    // Saturates at both ends instead of wrapping.
    assert_eq!(clamp_catalog_cursor(0, -1, 6), 0);
    assert_eq!(clamp_catalog_cursor(5, 1, 6), 5);
    // An empty filtered list (no driver name matches the search) always yields 0.
    assert_eq!(clamp_catalog_cursor(3, 1, 0), 0);
}

#[test]
fn catalog_cursor_pulled_back_into_a_narrowed_list() {
    // Cursor was on the last row of a 6-row list; after search narrows the list
    // to 2 rows, a move clamps the stale position into the new bounds first.
    assert_eq!(clamp_catalog_cursor(5, 0, 2), 1);
    assert_eq!(clamp_catalog_cursor(5, -1, 2), 0);
}

#[test]
fn default_ports_cover_all_supported_drivers() {
    assert_eq!(default_port_for_driver(UiDriver::Postgres), "5432");
    assert_eq!(default_port_for_driver(UiDriver::Mysql), "3306");
    assert_eq!(default_port_for_driver(UiDriver::SqlServer), "1433");
    assert_eq!(default_port_for_driver(UiDriver::Oracle), "1521");
    assert_eq!(default_port_for_driver(UiDriver::Sqlite), "");
}

#[test]
fn parse_connection_uri_supports_postgres_mysql_and_sqlite() {
    let pg = parse_connection_uri("postgres://alice:s3cret@db.example.com:5433/analytics?sslmode=verify-full")
        .expect("postgres URI should parse");
    assert_eq!(pg.driver, UiDriver::Postgres);
    assert_eq!(pg.host, "db.example.com");
    assert_eq!(pg.port, "5433");
    assert_eq!(pg.database, "analytics");
    assert_eq!(pg.username, "alice");
    assert_eq!(pg.password.as_deref(), Some("s3cret"));
    assert_eq!(pg.ssl_mode, Some(UiSslMode::VerifyFull));

    let jdbc_pg = parse_connection_uri("jdbc:postgresql://postgres@localhost:5433/fullstack_starter")
        .expect("jdbc postgres URI should parse");
    assert_eq!(jdbc_pg.driver, UiDriver::Postgres);
    assert_eq!(jdbc_pg.host, "localhost");
    assert_eq!(jdbc_pg.port, "5433");
    assert_eq!(jdbc_pg.database, "fullstack_starter");

    let mysql = parse_connection_uri("mysql://root@127.0.0.1/shop").expect("mysql URI should parse");
    assert_eq!(mysql.driver, UiDriver::Mysql);
    assert_eq!(mysql.port, "3306");
    assert_eq!(mysql.database, "shop");

    let sqlite = parse_connection_uri("sqlite:///tmp/local.db").expect("sqlite URI should parse");
    assert_eq!(sqlite.driver, UiDriver::Sqlite);
    assert_eq!(sqlite.database, "/tmp/local.db");
    assert!(sqlite.host.is_empty());
    assert!(sqlite.port.is_empty());
}

#[test]
fn parse_connection_uri_rejects_empty_or_invalid_scheme() {
    assert!(parse_connection_uri("").is_err());
    assert!(parse_connection_uri("sqlite://").is_err());
    assert!(parse_connection_uri("http://example.com").is_err());
}

#[test]
fn url_only_apply_parsed_uri_to_draft_populates_discrete_fields_and_clears_invalid() {
    let mut draft = UiConnectionDraft::default();
    apply_parsed_uri_to_draft("postgres://bob:pw@db.internal:5433/orders?sslmode=require", &mut draft);
    assert_eq!(draft.driver, UiDriver::Postgres);
    assert_eq!(draft.host, "db.internal");
    assert_eq!(draft.port, "5433");
    assert_eq!(draft.database, "orders");
    assert_eq!(draft.username, "bob");
    assert_eq!(draft.password, "pw");
    assert_eq!(draft.ssl_mode, UiSslMode::Require);

    apply_parsed_uri_to_draft("not-a-valid-uri", &mut draft);
    assert!(draft.host.is_empty());
    assert!(draft.port.is_empty());
    assert!(draft.database.is_empty());
    assert!(draft.username.is_empty());
}

#[test]
fn format_connection_url_preview_omits_password() {
    let pg = UiConnectionDraft {
        driver: UiDriver::Postgres,
        host: "localhost".to_owned(),
        port: "5433".to_owned(),
        database: "fullstack_starter".to_owned(),
        username: "postgres".to_owned(),
        password: "secret_password".to_owned(),
        ..UiConnectionDraft::default()
    };
    let preview = format_connection_url_preview(&pg);
    assert_eq!(preview, "postgresql://postgres@localhost:5433/fullstack_starter");
    assert!(!preview.contains("secret_password"));

    let sqlite = UiConnectionDraft {
        driver: UiDriver::Sqlite,
        database: "/tmp/demo.db".to_owned(),
        ..UiConnectionDraft::default()
    };
    assert_eq!(format_connection_url_preview(&sqlite), "sqlite:///tmp/demo.db");
}

#[test]
fn draft_is_normalized_before_it_is_used() {
    use super::normalize_draft;
    let mut draft = UiConnectionDraft {
        driver: UiDriver::Oracle,
        database: "FREEPDB1 ".to_owned(),
        username: " app ".to_owned(),
        password: " secret ".to_owned(),
        readonly: true,
        ..UiConnectionDraft::default()
    };
    normalize_draft(&mut draft);
    assert_eq!((draft.database.as_str(), draft.username.as_str()), ("FREEPDB1", "app"));
    assert_eq!(draft.password, " secret ");
    assert!(!draft.readonly);
}

#[test]
fn only_mysql_asks_for_tls_by_default() {
    use super::default_ssl_mode;
    assert_eq!(default_ssl_mode(UiDriver::Mysql), UiSslMode::Require);
    assert_eq!(default_ssl_mode(UiDriver::Postgres), UiSslMode::Disable);
    assert_eq!(default_ssl_mode(UiDriver::Oracle), UiSslMode::Disable);
}

#[test]
fn first_success_verifies_only_the_submitted_draft() {
    let submitted = UiConnectionDraft::default();
    let mut current = submitted.clone();
    assert!(super::verified_draft(submitted.clone(), &current).is_some());
    current.host = "changed.example".into();
    assert!(super::verified_draft(submitted, &current).is_none());
}

#[test]
fn editor_color_and_session_choice_round_trip_on_reopen_and_clear() {
    use super::{ConnectionColorTag, SavePasswordMode};
    use db_pro_protocol::UiEvent;
    use db_pro_runtime::{RuntimeEvent, RuntimeRequestId};

    for color in ConnectionColorTag::ALL {
        let mut draft = UiConnectionDraft {
            port: "5432".into(),
            tags: "work, local".into(),
            ..Default::default()
        };
        super::set_profile_options(&mut draft, SavePasswordMode::Session, color);
        let (config, _) = db_pro_ui_adapter::draft_to_domain(draft).unwrap();
        assert_eq!(config.color.as_deref(), color.name());
        assert!(config.tags.iter().any(|tag| tag == "auth:session-password"));
        let Some(UiEvent::ConnectionDraftLoaded { mut draft, .. }) =
            db_pro_ui_adapter::translate_event(RuntimeEvent::ConnectionDraftLoaded {
                request_id: RuntimeRequestId(1),
                connection_id: "profile".into(),
                config,
            })
        else {
            panic!("expected a loaded connection draft");
        };
        assert_eq!(super::profile_options(&draft), (SavePasswordMode::Session, color));
        assert_eq!(super::FieldKey::Tags.read(&draft), "work, local");
        super::set_profile_options(&mut draft, SavePasswordMode::Forever, ConnectionColorTag::None);
        let (config, _) = db_pro_ui_adapter::draft_to_domain(draft).unwrap();
        assert_eq!(config.color, None);
        assert_eq!(config.tags, ["work", "local"]);
    }
}
