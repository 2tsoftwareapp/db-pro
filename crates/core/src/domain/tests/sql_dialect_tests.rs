use super::*;

#[test]
fn quotes_each_driver_and_identifier() {
    let ansi = [
        "\"a\"\"b\"",
        "\"a`b\"",
        "\"a]b\"",
        "\"a.b\"",
        "\"order\"",
        "\"\"",
        "\" \"",
    ];
    let cases = [
        (DriverType::Postgres, ansi),
        (DriverType::SQLite, ansi),
        (DriverType::Oracle, ansi),
        (DriverType::MongoDb, ansi),
        (
            DriverType::Mysql,
            ["`a\"b`", "`a``b`", "`a]b`", "`a.b`", "`order`", "``", "` `"],
        ),
        (
            DriverType::SqlServer,
            ["[a\"b]", "[a`b]", "[a]]b]", "[a.b]", "[order]", "[]", "[ ]"],
        ),
    ];
    let identifiers = ["a\"b", "a`b", "a]b", "a.b", "order", "", " "];
    for (driver, expected) in cases {
        for (identifier, quoted) in identifiers.iter().zip(expected) {
            assert_eq!(quote_sql_identifier(driver, identifier), quoted, "{driver:?}");
        }
        assert_eq!(quote_qualified_sql_name(driver, &identifiers), expected.join("."));
        assert_eq!(quote_qualified_sql_name(driver, &[]), "");
        assert_eq!(qualified_sql_name(driver, "", "order"), expected[4]);
        assert_eq!(
            qualified_sql_name(driver, " ", "a.b"),
            format!("{}.{}", expected[6], expected[3])
        );
    }
}

#[test]
fn mariadb_uses_mysql_quoting() {
    let driver = DriverType::from_name("MariaDB").expect("supported driver alias");
    assert_eq!(
        quote_qualified_sql_name(driver, &["sales", "order`items"]),
        "`sales`.`order``items`"
    );
}
