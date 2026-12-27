use std::fs;
use std::io::Write;

use super::{enforce_log_retention, redact};

fn temp_dir(label: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("db-pro-logging-test-{label}-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn redacts_a_connection_uri_password_but_keeps_the_username() {
    let line = "connecting to postgres://admin:hunter2@db.example.com:5432/app";
    let redacted = redact(line);
    assert!(!redacted.contains("hunter2"));
    assert!(redacted.contains("admin"));
    assert!(redacted.contains("[REDACTED]"));
}

#[test]
fn redacts_password_key_value_pairs_in_either_quoting_style() {
    assert_eq!(redact(r#"password="s3cret""#), r#"password="[REDACTED]""#);
    assert_eq!(redact("password=s3cret"), "password=[REDACTED]");
    assert_eq!(redact("Password: s3cret"), "Password: [REDACTED]");
}

#[test]
fn redacts_tokens_secrets_and_api_keys() {
    assert!(redact("api_key=abc123").contains("[REDACTED]"));
    assert!(!redact("api_key=abc123").contains("abc123"));
    assert!(redact("secret: topsecret").contains("[REDACTED]"));
    assert!(redact("ssh passphrase=letmein").contains("[REDACTED]"));
    assert!(redact("Authorization: Bearer abc.def.ghi").contains("[REDACTED]"));
    assert!(!redact("Authorization: Bearer abc.def.ghi").contains("abc.def.ghi"));
}

#[test]
fn leaves_ordinary_log_text_untouched() {
    let line = "connected to connection_id=42 driver=postgres in 12ms";
    assert_eq!(redact(line), line);
}

#[test]
fn retention_deletes_the_oldest_files_once_the_file_count_cap_is_exceeded() {
    let dir = temp_dir("count-cap");
    for index in 0..5 {
        fs::write(dir.join(format!("db-pro.log.{index}")), b"x").expect("write log file");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    enforce_log_retention(&dir, 3, u64::MAX);

    let remaining: Vec<_> = fs::read_dir(&dir).expect("read dir").filter_map(Result::ok).collect();
    assert_eq!(remaining.len(), 3);
    assert!(!dir.join("db-pro.log.0").exists());
    assert!(!dir.join("db-pro.log.1").exists());
    assert!(dir.join("db-pro.log.4").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn retention_deletes_the_oldest_files_once_the_total_size_cap_is_exceeded() {
    let dir = temp_dir("size-cap");
    let mut file = fs::File::create(dir.join("db-pro.log.old")).expect("create old log");
    file.write_all(&[0u8; 40]).expect("write old log");
    drop(file);
    std::thread::sleep(std::time::Duration::from_millis(10));

    let mut file = fs::File::create(dir.join("db-pro.log.new")).expect("create new log");
    file.write_all(&[0u8; 40]).expect("write new log");
    drop(file);

    enforce_log_retention(&dir, 10, 50);

    assert!(!dir.join("db-pro.log.old").exists());
    assert!(dir.join("db-pro.log.new").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn redaction_keeps_the_context_that_follows_a_secret() {
    for (line, expected) in [
        ("password=foo host=db.local", "password=[REDACTED] host=db.local"),
        ("Password=my pass;User Id=sa", "Password=[REDACTED];User Id=sa"),
        ("?token=abc&sslmode=require", "?token=[REDACTED]&sslmode=require"),
        ("password='a b' port=5432", "password='[REDACTED]' port=5432"),
        (
            "Authorization: Bearer abc.def for user 7",
            "Authorization: Bearer [REDACTED] for user 7",
        ),
        (
            r#"{"password":"s3\"cret","host":"db"}"#,
            r#"{"password":"[REDACTED]","host":"db"}"#,
        ),
    ] {
        assert_eq!(redact(line), expected);
    }
}

#[test]
fn redaction_does_not_leak_the_tail_of_an_unquoted_secret() {
    for line in [
        "password=hunter two",
        "password=ab;cd&ef",
        "password=\"unterminated tail",
    ] {
        let redacted = redact(line);
        for leaked in ["two", "cd", "ef", "tail"] {
            assert!(!redacted.contains(leaked), "{redacted}");
        }
    }
}
