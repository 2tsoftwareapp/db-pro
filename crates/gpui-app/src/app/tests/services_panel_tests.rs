use super::*;

fn sample_entry(sql: &str, duration_ms: u64, row_count: Option<u64>, error: Option<&str>) -> ServiceLogEntry {
    ServiceLogEntry {
        connection_id: "conn-1".to_owned(),
        connection_name: "local_pg".to_owned(),
        timestamp: "12:34:56".to_owned(),
        sql: sql.to_owned(),
        duration_ms,
        row_count,
        error: error.map(str::to_owned),
    }
}

#[test]
fn push_bounded_service_log_evicts_oldest_when_at_capacity() {
    let mut log = Vec::new();
    for idx in 0..(MAX_SERVICES_LOG_ENTRIES + 12) {
        push_bounded_service_log(
            &mut log,
            sample_entry(&format!("SELECT {idx};"), idx as u64, Some(1), None),
        );
    }

    assert_eq!(log.len(), MAX_SERVICES_LOG_ENTRIES);
    assert_eq!(log.first().map(|e| e.sql.as_str()), Some("SELECT 12;"));
    assert_eq!(
        log.last().map(|e| e.sql.as_str()),
        Some(format!("SELECT {};", MAX_SERVICES_LOG_ENTRIES + 11).as_str())
    );
}

#[test]
fn short_sql_preview_collapses_whitespace_and_truncates() {
    assert_eq!(short_sql_preview("   \n\t ", 20), "(empty)");
    assert_eq!(
        short_sql_preview("SELECT\n  *\nFROM   users", 40),
        "SELECT * FROM users"
    );
    assert_eq!(short_sql_preview("SELECT 1234567890", 8), "SELECT 1…");
}

#[test]
fn format_service_outcome_handles_connected_success_and_error() {
    assert_eq!(
        format_service_outcome(&sample_entry("Connected", 0, None, None)),
        "Connected"
    );
    assert_eq!(
        format_service_outcome(&sample_entry("SELECT 1", 42, Some(7), None)),
        "7 rows retrieved in 42 ms"
    );
    assert_eq!(
        format_service_outcome(&sample_entry("BEGIN", 5, None, None)),
        "Completed in 5 ms"
    );
    assert_eq!(
        format_service_outcome(&sample_entry("SELECT bad", 0, None, Some("syntax error"))),
        "Error: syntax error"
    );
}
