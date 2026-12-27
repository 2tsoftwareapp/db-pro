use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use serde_json::json;

const LOG_FILE: &str = "mcp-audit.log";
/// Once the log reaches this size it is renamed to `mcp-audit.log.1`, replacing the previous one.
const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;

/// One MCP tool invocation: who asked, against which connection, what it ran (a SQL statement
/// for the query/explain tools, or the tool's own arguments otherwise), and how it went.
pub struct Entry<'a> {
    pub client: &'a str,
    pub connection_id: &'a str,
    pub tool: &'a str,
    pub detail: &'a str,
    pub duration: Duration,
    pub ok: bool,
}

/// Appends one JSON line to `<data_dir>/mcp-audit.log`.
///
/// A local file rather than a new `meta.db` table: this is an append-only side log with no
/// query needs of its own, so a schema migration would add risk for no benefit here.
pub fn record(data_dir: &Path, entry: &Entry<'_>) {
    let line = json!({
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "client": entry.client,
        "connection_id": entry.connection_id,
        "tool": entry.tool,
        "detail": entry.detail,
        "duration_ms": entry.duration.as_millis(),
        "ok": entry.ok,
    });
    let path = data_dir.join(LOG_FILE);
    rotate_if_large(&path);
    // stderr only: stdout carries the JSON-RPC stream.
    if let Err(error) = open_private(&path).and_then(|mut file| writeln!(file, "{line}")) {
        eprintln!("warning: could not write the MCP audit log: {error}");
    }
}

fn rotate_if_large(path: &Path) {
    if std::fs::metadata(path).is_ok_and(|metadata| metadata.len() >= MAX_LOG_BYTES) {
        if let Err(error) = std::fs::rename(path, path.with_extension("log.1")) {
            eprintln!("warning: could not rotate the MCP audit log: {error}");
        }
    }
}

/// Opens the log for appending, owner-only on Unix: SQL literals may be sensitive.
fn open_private(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(path)?;
    // `mode` applies only on creation; tighten a log written before this restriction too.
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    Ok(file)
}

#[cfg(test)]
#[path = "../tests/mcp_audit_tests.rs"]
mod tests;
