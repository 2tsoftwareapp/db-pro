use super::*;

fn run(rows: u64, total: Option<u64>) -> ExportRun {
    ExportRun {
        request_id: RequestId(7),
        origin: ExportOrigin::Query("query-1".to_owned()),
        path: PathBuf::from("orders.csv"),
        rows,
        total,
        reads_database: true,
        stopping: false,
    }
}

#[test]
fn progress_names_the_total_only_while_it_holds() {
    assert_eq!(
        run(12_000, Some(150_000)).progress_label(),
        "Exporting 12,000 of 150,000 rows"
    );
    assert_eq!(run(12_000, None).progress_label(), "Exporting, 12,000 rows written");
    // The table grew since it was counted.
    assert_eq!(run(20, Some(10)).progress_label(), "Exporting, 20 rows written");
}

#[test]
fn a_stopping_export_says_so() {
    let mut run = run(5, None);
    run.stopping = true;
    assert_eq!(run.progress_label(), "Stopping the export…");
}

#[test]
fn a_reason_is_shown_without_its_error_kind() {
    assert_eq!(plain_reason("internal: Could not write a.csv"), "Could not write a.csv");
    assert_eq!(
        plain_reason("query failed: no such table"),
        "query failed: no such table"
    );
}
