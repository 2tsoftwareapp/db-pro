use super::*;

fn temp_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("db-pro-mcp-audit-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn entry() -> Entry<'static> {
    Entry {
        client: "test",
        connection_id: "conn-1",
        tool: "run_readonly_query",
        detail: "select 1",
        duration: Duration::from_millis(5),
        ok: true,
    }
}

#[test]
fn records_the_connection_id() {
    let dir = temp_dir();
    record(&dir, &entry());
    let line = std::fs::read_to_string(dir.join(LOG_FILE)).expect("log");
    let value: serde_json::Value = serde_json::from_str(line.trim()).expect("json line");
    assert_eq!(value["connection_id"], "conn-1");
}

#[cfg(unix)]
#[test]
fn the_log_is_owner_only_even_when_it_already_existed() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir();
    let path = dir.join(LOG_FILE);
    std::fs::write(&path, "").expect("seed");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("chmod");

    record(&dir, &entry());

    let mode = std::fs::metadata(&path).expect("metadata").permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_full_log_is_rotated() {
    let dir = temp_dir();
    let path = dir.join(LOG_FILE);
    File::create(&path)
        .and_then(|file| file.set_len(MAX_LOG_BYTES))
        .expect("seed");

    record(&dir, &entry());

    assert_eq!(
        std::fs::metadata(dir.join("mcp-audit.log.1")).expect("rotated").len(),
        MAX_LOG_BYTES
    );
    assert!(std::fs::metadata(&path).expect("fresh log").len() < 1024);
}
