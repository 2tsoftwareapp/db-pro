use super::*;

fn relation(sql: &str, source: DdlSource) -> RelationDdl {
    RelationDdl {
        sql: sql.to_owned(),
        source,
    }
}

fn loaded_event(id: u64, sql: &str) -> UiEvent {
    UiEvent::TableDdlLoaded {
        request_id: RequestId(id),
        ddl: relation(sql, DdlSource::Stored),
    }
}

fn waiting(id: u64) -> TableDdl {
    TableDdl {
        request: Some(RequestId(id)),
        ..Default::default()
    }
}

#[test]
fn only_the_answer_to_its_own_request_is_taken() {
    let mut ddl = waiting(42);
    assert!(!ddl.on_event(&loaded_event(999, "CREATE TABLE other (id INT);")));
    // A schema script has its own event, even under the same id.
    assert!(!ddl.on_event(&UiEvent::SchemaDdlLoaded {
        request_id: RequestId(42),
        sql: "-- Schema app".to_owned(),
    }));
    assert_eq!((ddl.request, &ddl.loaded), (Some(RequestId(42)), &None));

    assert!(ddl.on_event(&loaded_event(42, "CREATE TABLE jobs (id INT);")));
    assert_eq!(ddl.request, None);
    assert_eq!(ddl.loaded.unwrap().sql, "CREATE TABLE jobs (id INT);");
}

#[test]
fn a_failure_is_shown_once_and_not_retried_by_itself() {
    let mut ddl = waiting(7);
    assert!(ddl.on_event(&UiEvent::QueryFailed {
        request_id: RequestId(7),
        message: "table not found".to_owned(),
    }));
    assert_eq!(ddl.error.as_deref(), Some("table not found"));
    assert!(!ddl.needs_load());
}

#[test]
fn a_failure_after_a_refresh_leaves_no_old_ddl_to_copy() {
    let mut ddl = waiting(7);
    ddl.on_event(&loaded_event(7, "CREATE TABLE jobs (id INT);"));
    ddl.request = Some(RequestId(8));
    ddl.on_event(&UiEvent::QueryFailed {
        request_id: RequestId(8),
        message: "table not found".to_owned(),
    });
    assert_eq!(ddl.loaded, None);
}

#[test]
fn a_schema_refresh_replaces_the_ddl_and_drops_a_late_answer() {
    let mut ddl = TableDdl::default();
    assert!(ddl.needs_load());
    ddl.request = Some(RequestId(1));
    assert!(!ddl.needs_load());

    ddl.mark_stale();
    assert!(ddl.needs_load());
    assert!(!ddl.on_event(&loaded_event(1, "CREATE TABLE old (id INT);")));
    assert_eq!(ddl.loaded, None);
}

#[test]
fn only_reconstructed_ddl_carries_a_warning() {
    let stored = relation("CREATE TABLE t (id INT);\n\n", DdlSource::Stored);
    assert_eq!(ddl_document(&stored, "SQLite"), "CREATE TABLE t (id INT);\n");

    let rebuilt = ddl_document(
        &relation("CREATE TABLE t (id int);\n", DdlSource::Reconstructed),
        "PostgreSQL",
    );
    let (warning, sql) = rebuilt.split_once("\n\n").unwrap();
    assert!(warning.lines().all(|line| line.starts_with("-- ")), "{warning}");
    assert!(warning.contains("PostgreSQL"));
    assert_eq!(sql, "CREATE TABLE t (id int);\n");
}
