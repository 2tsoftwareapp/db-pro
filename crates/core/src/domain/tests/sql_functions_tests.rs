use std::collections::HashSet;

use super::*;

#[test]
fn entries_are_unique_within_one_engine() {
    for own in [POSTGRES, SQLITE] {
        let mut names = HashSet::new();
        for doc in own.iter().chain(SHARED) {
            assert!(names.insert(doc.name), "{} is listed twice", doc.name);
            assert!(doc.signature.starts_with(doc.name), "{}", doc.name);
            assert_eq!(doc.name, doc.name.to_ascii_lowercase());
        }
    }
}

#[test]
fn lookup_ignores_case_and_respects_the_engine() {
    assert_eq!(
        sql_function_doc(DriverType::Postgres, "DATE_TRUNC").unwrap().name,
        "date_trunc"
    );
    assert!(sql_function_doc(DriverType::SQLite, "date_trunc").is_none());
    assert_eq!(
        sql_function_doc(DriverType::SQLite, "strftime").unwrap().returns,
        "text"
    );
    assert!(sql_function_doc(DriverType::SQLite, "count").is_some());
    assert!(sql_function_doc(DriverType::Mysql, "count").is_none());
}
