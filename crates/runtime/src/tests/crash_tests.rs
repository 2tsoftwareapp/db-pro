use super::*;

fn data_dir() -> PathBuf {
    std::env::temp_dir().join(format!("db-pro-crash-{}", uuid::Uuid::new_v4()))
}

#[test]
fn a_report_is_offered_once_and_hides_credentials() {
    let data_dir = data_dir();
    assert_eq!(take_unseen_crash_report(&data_dir).expect("no directory"), None);

    let path = write_report(&data_dir, "1.0.0", "password=hunter2 rejected", "lib.rs:1:1", "frames").expect("writes");

    let report = fs::read_to_string(&path).expect("report");
    assert!(
        report.contains("DB Pro 1.0.0") && report.contains("lib.rs:1:1"),
        "{report}"
    );
    assert!(!report.contains("hunter2"), "{report}");
    assert_eq!(take_unseen_crash_report(&data_dir).expect("reads"), Some(path));
    assert_eq!(take_unseen_crash_report(&data_dir).expect("reads"), None);
}

#[test]
fn only_the_newest_reports_are_kept() {
    let data_dir = data_dir();
    let mut written = Vec::new();
    for _ in 0..REPORTS_KEPT + 2 {
        written.push(write_report(&data_dir, "1.0.0", "boom", "", "").expect("writes"));
        std::thread::sleep(std::time::Duration::from_millis(2));
    }

    assert_eq!(reports(&data_dir.join(CRASH_DIR)).expect("lists"), written[2..]);
}
