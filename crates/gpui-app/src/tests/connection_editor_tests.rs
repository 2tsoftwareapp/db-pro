use db_pro_protocol::{UiDriver, UiSslMode};

use super::{default_port_for_driver, parse_connection_uri};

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
