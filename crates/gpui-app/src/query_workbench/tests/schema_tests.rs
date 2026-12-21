use super::*;

#[test]
fn default_schema_index_prefers_public_and_oracle_single_schema() {
    let pg = vec!["analytics".to_owned(), "public".to_owned()];
    assert_eq!(default_schema_index(&pg, "PostgreSQL"), Some(1));
    assert!(supports_query_schema("PostgreSQL"));
    assert!(!supports_query_schema("SQLite"));

    let single = vec!["main".to_owned()];
    assert_eq!(default_schema_index(&single, "SQLite"), Some(0));

    let oracle = vec!["HR".to_owned(), "APP".to_owned()];
    assert_eq!(default_schema_index(&oracle, "Oracle"), Some(0));
    assert!(supports_query_schema("Oracle"));
}
