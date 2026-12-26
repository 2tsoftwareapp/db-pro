use std::io::Write;
use std::path::Path;
use std::time::Duration;

use serde_json::json;

/// Appends one JSON line per MCP tool invocation to `<data_dir>/mcp-audit.log`: client
/// identity, the tool name, what it ran (a SQL statement for the query/explain tools, or the
/// tool's own arguments otherwise), how long it took, and whether it succeeded.
///
/// A local file rather than a new `meta.db` table: this is an append-only side log with no
/// query needs of its own, so a schema migration would add risk for no benefit here.
pub fn record(data_dir: &Path, client: &str, tool: &str, detail: &str, duration: Duration, ok: bool) {
    let entry = json!({
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "client": client,
        "tool": tool,
        "detail": detail,
        "duration_ms": duration.as_millis(),
        "ok": ok,
    });
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("mcp-audit.log"))
    else {
        return;
    };
    let _ = writeln!(file, "{entry}");
}
