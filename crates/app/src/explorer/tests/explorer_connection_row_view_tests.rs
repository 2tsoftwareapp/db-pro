use super::*;
use crate::UiSslMode;

#[test]
fn connection_badges_identify_each_provider_and_preserve_errors() {
    for (driver, expected) in [("PostgreSQL", "PG"), ("SQLite", "SQLITE"), ("MySQL", "MYSQL"), ("SQL Server", "MSSQL"), ("Oracle", "ORA"), ("FutureDB", "FutureDB")] {
        let connection = UiConnectionSummary {
            id: "badge-test".into(), name: "Badge test".into(), host: String::new(),
            port: 0, database: String::new(), username: String::new(), driver: driver.into(),
            ssl_mode: UiSslMode::Disable, readonly: false, create_if_missing: false,
            mongo_uri: None, tags: vec![], group: None, favorite: false, environment: Default::default(),
        };
        let mut context = ConnectionRowContext {
            theme: DbProTheme::dark(), connection: &connection,
            is_connected: true, is_active: true, is_connecting: false, is_failed: false,
            modifier: "Ctrl",
        };
        assert_eq!(context.badge_text(), expected);
        context.is_failed = true;
        assert_eq!(context.badge_text(), "ERR");
    }
}
