use std::fs;
use std::io::Read;

use zip::ZipArchive;

use super::{build_diagnostics_bundle, diagnostics_metadata_json, open_log, LogFile};

fn temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("db-pro-diagnostics-test-{label}-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn bundle_contains_metadata_and_every_log_file_but_nothing_else() {
    let data_dir = temp_dir("bundle");
    let log_dir = data_dir.join("logs");
    fs::create_dir_all(&log_dir).expect("create logs dir");
    fs::write(log_dir.join("db-pro.log.2026-12-26"), b"hello from today's log").expect("write log");
    let secrets_dir = data_dir.join("secrets");
    fs::create_dir_all(&secrets_dir).expect("create secrets dir");
    fs::write(secrets_dir.join("vault.key"), b"super-secret-key-material").expect("write secret");

    let bundle_path = data_dir.join("bundle.zip");
    build_diagnostics_bundle(&data_dir, &bundle_path, "9.9.9").expect("build bundle");

    let file = fs::File::open(&bundle_path).expect("open bundle");
    let mut archive = ZipArchive::new(file).expect("read bundle as zip");

    let mut names: Vec<String> = (0..archive.len())
        .map(|index| {
            archive
                .by_index(index)
                .expect("zip entry")
                .name()
                .expect("zip entry name")
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(names, vec!["diagnostics.json", "logs/db-pro.log.2026-12-26"]);

    let mut metadata = String::new();
    archive
        .by_name("diagnostics.json")
        .expect("diagnostics.json entry")
        .read_to_string(&mut metadata)
        .expect("read diagnostics.json");
    assert!(metadata.contains("\"app_version\": \"9.9.9\""));
    assert!(metadata.contains(std::env::consts::OS));

    let mut log_contents = String::new();
    archive
        .by_name("logs/db-pro.log.2026-12-26")
        .expect("log entry")
        .read_to_string(&mut log_contents)
        .expect("read log entry");
    assert_eq!(log_contents, "hello from today's log");

    let _ = fs::remove_dir_all(&data_dir);
}

#[test]
fn bundle_has_only_metadata_when_there_are_no_logs_yet() {
    let data_dir = temp_dir("no-logs");
    let bundle_path = data_dir.join("bundle.zip");

    build_diagnostics_bundle(&data_dir, &bundle_path, "1.0.0").expect("build bundle");

    let file = fs::File::open(&bundle_path).expect("open bundle");
    let archive = ZipArchive::new(file).expect("read bundle as zip");
    assert_eq!(archive.len(), 1);

    let _ = fs::remove_dir_all(&data_dir);
}

#[test]
fn a_bundle_saved_inside_the_log_directory_does_not_include_itself() {
    let data_dir = temp_dir("inside-logs");
    let log_dir = data_dir.join("logs");
    fs::create_dir_all(&log_dir).expect("create logs dir");
    fs::write(log_dir.join("db-pro.log.2026-12-26"), b"line").expect("write log");

    let bundle_path = log_dir.join("bundle.zip");
    build_diagnostics_bundle(&data_dir, &bundle_path, "1.0.0").expect("build bundle");

    let file = fs::File::open(&bundle_path).expect("open bundle");
    let archive = ZipArchive::new(file).expect("read bundle as zip");
    assert_eq!(archive.len(), 2);

    let _ = fs::remove_dir_all(&data_dir);
}

#[test]
fn a_log_rotated_away_after_listing_is_skipped() {
    let bundle = std::env::temp_dir().join("db-pro-bundle.zip");
    let gone = std::env::temp_dir().join(format!("db-pro-gone-{}.log", uuid::Uuid::new_v4()));
    assert!(matches!(open_log(&gone, &bundle).expect("not an error"), LogFile::Gone));
}

#[test]
fn the_metadata_names_the_logs_that_were_skipped() {
    let metadata = diagnostics_metadata_json("1.0.0", &["db-pro.log.1".to_owned()]).expect("serializes");
    let value: serde_json::Value = serde_json::from_str(&metadata).expect("json");
    assert_eq!(value["skipped_logs"], serde_json::json!(["db-pro.log.1"]));
}

#[cfg(unix)]
#[test]
fn a_dangling_link_in_the_log_directory_is_left_out() {
    let data_dir = temp_dir("dangling");
    let logs = data_dir.join("logs");
    fs::create_dir_all(&logs).expect("log directory");
    std::os::unix::fs::symlink(data_dir.join("nowhere"), logs.join("gone.log")).expect("symlink");
    let bundle = data_dir.join("bundle.zip");

    build_diagnostics_bundle(&data_dir, &bundle, "1.0.0").expect("export succeeds");

    let mut archive = ZipArchive::new(fs::File::open(&bundle).expect("bundle")).expect("zip");
    assert_eq!(archive.len(), 1);
    let mut metadata = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("diagnostics.json").expect("metadata"),
        &mut metadata,
    )
    .expect("readable");
    let metadata: serde_json::Value = serde_json::from_str(&metadata).expect("json");
    // A link is never a log, so it is not reported as one that rotated away.
    assert_eq!(metadata["skipped_logs"], serde_json::json!([]));
}
