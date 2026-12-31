use super::*;

fn connection(driver: &str, database: &str) -> UiConnectionSummary {
    UiConnectionSummary {
        id: "connection-1".into(),
        name: "Analytics".into(),
        host: "db.example.com".into(),
        port: 5432,
        database: database.into(),
        username: "private-user".into(),
        driver: driver.into(),
        ssl_mode: db_pro_protocol::UiSslMode::Require,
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
fn file_targets_show_only_the_file_name() {
    assert_eq!(
        saved_connection_target(&connection("SQLite", "/Users/private-user/data/notes.sqlite")),
        "notes.sqlite"
    );
    assert_eq!(
        saved_connection_target(&connection("DuckDB", r"C:\Users\private-user\sales.duckdb")),
        "sales.duckdb"
    );
    assert_eq!(saved_connection_target(&connection("SQLite", ":memory:")), ":memory:");
}

#[test]
fn network_targets_show_host_optional_port_and_database() {
    let mut summary = connection("PostgreSQL", "reports");
    assert_eq!(saved_connection_target(&summary), "db.example.com:5432/reports");
    summary.port = 0;
    assert_eq!(saved_connection_target(&summary), "db.example.com/reports");
    summary.host = "::1".into();
    summary.port = 5432;
    assert_eq!(saved_connection_target(&summary), "[::1]:5432/reports");
}

#[test]
fn mongo_targets_omit_userinfo_and_options() {
    let mut summary = connection("MongoDB", "");
    summary.host.clear();
    summary.mongo_uri = Some(
        "mongodb://private-user:private-pass@db.example.com:27017,replica.example.com/reports?token=secret#fragment"
            .into(),
    );
    assert_eq!(
        saved_connection_target(&summary),
        "db.example.com:27017, replica.example.com/reports"
    );
    summary.mongo_uri = Some("mongodb+srv://cluster.example.com/reports?retryWrites=true".into());
    assert_eq!(saved_connection_target(&summary), "cluster.example.com/reports");
}

#[test]
fn uri_text_in_structured_fields_is_never_displayed() {
    let uri = "postgres://private-user:private-pass@db.example.com/reports";
    assert_eq!(saved_connection_target(&connection("SQLite", uri)), TARGET_UNAVAILABLE);
    let mut summary = connection("PostgreSQL", uri);
    assert_eq!(saved_connection_target(&summary), "db.example.com:5432");
    summary.host = uri.into();
    assert_eq!(saved_connection_target(&summary), TARGET_UNAVAILABLE);
}

#[test]
fn welcome_connections_limits_the_list_and_counts_only_the_remainder() {
    let connections: Vec<_> = (0..11)
        .map(|index| UiConnectionSummary {
            id: index.to_string(),
            ..connection("SQLite", "notes.sqlite")
        })
        .collect();
    assert_eq!(welcome_connections(&[]), (&[][..], 0));
    assert_eq!(welcome_connections(&connections[..3]), (&connections[..3], 0));
    assert_eq!(welcome_connections(&connections[..8]), (&connections[..8], 0));
    assert_eq!(welcome_connections(&connections), (&connections[..8], 3));
}
