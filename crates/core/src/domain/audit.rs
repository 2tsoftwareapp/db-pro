//! Database activity / audit event model (#258).
//!
//! Source contract (PostgreSQL-first, explicit configuration only):
//! - Connection tag `audit:csvlog=<path>` points at a readable PostgreSQL CSV
//!   log file produced when `logging_collector=on` and `log_destination`
//!   includes `csvlog`. DB Pro never enables server logging automatically.
//! - Optional extension probe for `pgaudit` provides setup guidance only;
//!   pgaudit itself writes into the same server log stream.
//! - Application/agent logs are a separate surface and must not be mixed here.

use serde::{Deserialize, Serialize};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Connection tag prefix for the configured CSV log path.
pub const AUDIT_CSVLOG_TAG_PREFIX: &str = "audit:csvlog=";

/// How the audit source is currently available.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditSourceKind {
    /// User-configured PostgreSQL CSV log file.
    PostgresCsvLog,
    /// No readable source; UI must show `guidance`.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditSourceStatus {
    pub kind: AuditSourceKind,
    pub path: Option<String>,
    /// True when `CREATE EXTENSION pgaudit` is present (guidance only).
    pub pgaudit_extension_present: bool,
    pub guidance: String,
}

impl AuditSourceStatus {
    pub fn unavailable(guidance: impl Into<String>) -> Self {
        Self {
            kind: AuditSourceKind::Unavailable,
            path: None,
            pgaudit_extension_present: false,
            guidance: guidance.into(),
        }
    }
}

/// One normalized audit / activity event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEvent {
    /// Stable local identity for bookmark/export (not a server id).
    pub id: String,
    pub timestamp: Option<String>,
    pub username: Option<String>,
    pub database: Option<String>,
    pub severity: Option<String>,
    pub command_tag: Option<String>,
    pub application_name: Option<String>,
    pub client_addr: Option<String>,
    pub message: String,
    pub query: Option<String>,
    pub detail: Option<String>,
    /// True when message/query were redacted before leaving the service.
    pub redacted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AuditFilter {
    pub text: String,
    pub database: String,
    pub username: String,
    pub severity: String,
    pub command_tag: String,
}

impl AuditFilter {
    pub fn matches(&self, event: &AuditEvent) -> bool {
        let contains = |needle: &str, hay: Option<&str>, fallback: &str| {
            let n = needle.trim();
            if n.is_empty() {
                return true;
            }
            hay.unwrap_or(fallback)
                .to_ascii_lowercase()
                .contains(&n.to_ascii_lowercase())
        };
        if !contains(&self.database, event.database.as_deref(), "") {
            return false;
        }
        if !contains(&self.username, event.username.as_deref(), "") {
            return false;
        }
        if !contains(&self.severity, event.severity.as_deref(), "") {
            return false;
        }
        if !contains(&self.command_tag, event.command_tag.as_deref(), "") {
            return false;
        }
        let t = self.text.trim();
        if t.is_empty() {
            return true;
        }
        let t = t.to_ascii_lowercase();
        event.message.to_ascii_lowercase().contains(&t)
            || event.query.as_deref().unwrap_or("").to_ascii_lowercase().contains(&t)
            || event.detail.as_deref().unwrap_or("").to_ascii_lowercase().contains(&t)
            || event
                .application_name
                .as_deref()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains(&t)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditPage {
    pub source: AuditSourceStatus,
    pub events: Vec<AuditEvent>,
    /// Bytes offset from end used for this page (for incremental follow-ups).
    pub scanned_bytes: u64,
    pub truncated: bool,
    pub export_warning: String,
}

/// Resolve `audit:csvlog=` from connection tags.
pub fn csvlog_path_from_tags(tags: &[String]) -> Option<PathBuf> {
    tags.iter().find_map(|tag| {
        let trimmed = tag.trim();
        trimmed
            .strip_prefix(AUDIT_CSVLOG_TAG_PREFIX)
            .or_else(|| trimmed.strip_prefix("audit:csvlog:"))
            .map(|p| PathBuf::from(p.trim()))
            .filter(|p| !p.as_os_str().is_empty())
    })
}

/// Redact obvious credential material from free-form log text.
/// Deterministic, dependency-free heuristics (not a full secret scanner).
pub fn redact_secrets(input: &str) -> (String, bool) {
    let mut out = input.to_string();
    let mut changed = false;
    redact_key_value_credentials(&mut out, &mut changed);
    redact_bearer_tokens(&mut out, &mut changed);
    redact_url_credentials(&mut out, &mut changed);
    redact_sql_credential_literals(&mut out, &mut changed);
    (out, changed)
}

fn redact_key_value_credentials(out: &mut String, changed: &mut bool) {
    for key in ["password", "pwd", "passphrase"] {
        let mut from = 0;
        while let Some(relative) = find_ci(&out[from..], key) {
            let key_end = from + relative + key.len();
            let equals = skip_inline_whitespace(out.as_bytes(), key_end);
            if out.as_bytes().get(equals) != Some(&b'=') {
                from = key_end;
                continue;
            }
            let start = skip_inline_whitespace(out.as_bytes(), equals + 1);
            let (content, end) = connection_credential_range(out, start)
                .unwrap_or_else(|| (start, bare_credential_end(out.as_bytes(), start)));
            if end > content {
                out.replace_range(content..end, "***");
                *changed = true;
                from = content + 3;
            } else {
                from = start;
            }
        }
    }
}

fn redact_bearer_tokens(out: &mut String, changed: &mut bool) {
    let mut from = 0;
    while let Some(relative) = find_ci(&out[from..], "bearer ") {
        let start = from + relative + "bearer ".len();
        let end = out[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | ','))
            .map_or(out.len(), |offset| start + offset);
        if end > start {
            out.replace_range(start..end, "***");
            *changed = true;
            from = start + 3;
        } else {
            from = start;
        }
    }
}

// postgresql://user:secret@host → postgresql://user:***@host
fn redact_url_credentials(out: &mut String, changed: &mut bool) {
    for scheme in ["postgresql://", "postgres://", "mysql://"] {
        let mut from = 0;
        while let Some(relative) = find_ci(&out[from..], scheme) {
            let after = from + relative + scheme.len();
            from = after;
            if let Some(colon) = out[after..].find(':') {
                let secret_start = after + colon + 1;
                if let Some(at) = out[secret_start..].find('@') {
                    let secret_end = secret_start + at;
                    if secret_end > secret_start {
                        out.replace_range(secret_start..secret_end, "***");
                        *changed = true;
                        from = secret_start + 3;
                    }
                }
            }
        }
    }
}

/// Redact SQL credential literals — `PASSWORD 'p'`, `IDENTIFIED BY "p"` — the
/// forms an administrative statement carries once it reaches query history or a
/// logged statement. Every occurrence is redacted, not just the first, because
/// a batch routinely sets more than one password.
fn redact_sql_credential_literals(out: &mut String, changed: &mut bool) {
    // `to_ascii_lowercase` only touches ASCII bytes, so indices stay aligned
    // with `out` and an ASCII quote byte can never occur inside a multi-byte
    // character.
    for (from, to) in credential_literal_ranges(out).into_iter().rev() {
        out.replace_range(from..to, "***");
        *changed = true;
    }
}

/// Keywords that introduce a credential literal, lowercase and ASCII-only.
const CREDENTIAL_KEYWORDS: [&str; 2] = ["password", "identified by"];

/// Byte ranges of every quoted literal that follows a credential keyword.
fn credential_literal_ranges(input: &str) -> Vec<(usize, usize)> {
    let lower = input.to_ascii_lowercase();
    let bytes = input.as_bytes();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut consumed_until = 0;
    for start in credential_keyword_starts(&lower) {
        if start < consumed_until {
            continue;
        }
        let Some(keyword) = CREDENTIAL_KEYWORDS
            .iter()
            .find(|keyword| lower[start..].starts_with(*keyword))
        else {
            continue;
        };
        let literal_at = skip_inline_whitespace(bytes, start + keyword.len());
        let Some((content, end)) = credential_content_range(input, literal_at) else {
            continue;
        };
        if end > content {
            ranges.push((content, end));
        }
        consumed_until = end;
    }
    ranges
}

/// Offset of each credential keyword that starts a word, ascending.
fn credential_keyword_starts(lower: &str) -> Vec<usize> {
    let bytes = lower.as_bytes();
    let mut starts: Vec<usize> = Vec::new();
    for keyword in CREDENTIAL_KEYWORDS {
        let mut from = 0;
        while let Some(rel) = lower[from..].find(keyword) {
            let start = from + rel;
            from = start + keyword.len();
            let joined_to_a_word =
                start > 0 && matches!(bytes[start - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_');
            if !joined_to_a_word {
                starts.push(start);
            }
        }
    }
    starts.sort_unstable();
    starts
}

/// A connection-string value is normally one quoted or unquoted token. When a
/// quoted token is immediately concatenated with more bytes, redact the whole
/// malformed token instead of leaving the unquoted suffix behind.
fn connection_credential_range(input: &str, start: usize) -> Option<(usize, usize)> {
    let bytes = input.as_bytes();
    let (content, end) = credential_content_range(input, start)?;
    if !matches!(bytes.get(start), Some(b'\'' | b'"')) {
        return Some((content, end));
    }
    let after_quote = end + 1;
    if bytes.get(after_quote).is_none_or(|byte| byte.is_ascii_whitespace()) {
        return Some((content, end));
    }
    Some((start, bare_credential_end(bytes, after_quote)))
}

/// Libpq unquoted values end at unescaped whitespace; punctuation belongs to the value.
fn bare_credential_end(bytes: &[u8], mut at: usize) -> usize {
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'\\' => at = (at + 2).min(bytes.len()),
            byte if byte.is_ascii_whitespace() => break,
            _ => at += 1,
        }
    }
    at
}

/// Find a credential value without normalizing dollar-quote tags: they are case-sensitive.
fn credential_content_range(input: &str, mut at: usize) -> Option<(usize, usize)> {
    let bytes = input.as_bytes();
    if matches!(bytes.get(at), Some(b'e' | b'E')) && bytes.get(at + 1) == Some(&b'\'') {
        at += 1;
    } else if matches!(bytes.get(at), Some(b'u' | b'U')) && bytes.get(at + 1..at + 3) == Some(b"&'") {
        at += 2;
    }
    match bytes.get(at)? {
        &quote @ (b'\'' | b'"') => Some((at + 1, quoted_literal_end(bytes, at + 1, quote))),
        b'$' => {
            let tag_end = input[at + 1..].find('$')? + at + 1;
            let tag = &input[at + 1..tag_end];
            if !tag
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80)
            {
                return None;
            }
            let delimiter = &input[at..=tag_end];
            let content = tag_end + 1;
            let end = input[content..]
                .find(delimiter)
                .map_or(input.len(), |offset| content + offset);
            Some((content, end))
        }
        _ => None,
    }
}

fn skip_inline_whitespace(bytes: &[u8], mut at: usize) -> usize {
    loop {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        if bytes.get(at..at + 2) == Some(b"--") {
            while bytes.get(at).is_some_and(|byte| *byte != b'\n') {
                at += 1;
            }
        } else if bytes.get(at..at + 2) == Some(b"/*") {
            at = skip_block_comment(bytes, at + 2);
        } else {
            return at;
        }
    }
}

fn skip_block_comment(bytes: &[u8], mut at: usize) -> usize {
    let mut depth = 1usize;
    while at < bytes.len() && depth > 0 {
        match bytes.get(at..at + 2) {
            Some(b"/*") => {
                depth += 1;
                at += 2;
            }
            Some(b"*/") => {
                depth -= 1;
                at += 2;
            }
            _ => at += 1,
        }
    }
    at
}

/// Index of the closing quote of the literal whose content starts at `content`,
/// honouring doubled quotes; an unterminated literal runs to the end.
fn quoted_literal_end(bytes: &[u8], content: usize, quote: u8) -> usize {
    let mut cursor = content;
    loop {
        match bytes.get(cursor) {
            None => break bytes.len(),
            Some(b'\\') => cursor = (cursor + 2).min(bytes.len()),
            Some(&b) if b == quote => {
                if bytes.get(cursor + 1) == Some(&quote) {
                    cursor += 2;
                    continue;
                }
                break cursor;
            }
            Some(_) => cursor += 1,
        }
    }
}

fn find_ci(haystack: &str, needle: &str) -> Option<usize> {
    haystack.to_ascii_lowercase().find(&needle.to_ascii_lowercase())
}

fn field(cols: &[String], idx: usize) -> Option<String> {
    cols.get(idx).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Parse one PostgreSQL CSV log line into an [`AuditEvent`].
// cc-scan:allow LONG_FUNCTION — linear pipeline — one cohesive pass
pub fn parse_postgres_csv_line(line: &str) -> Option<AuditEvent> {
    let cols = parse_csv_line(line)?;
    if cols.len() < 14 {
        return None;
    }
    let timestamp = field(&cols, 0);
    let username = field(&cols, 1);
    let database = field(&cols, 2);
    let client_addr = field(&cols, 4);
    let command_tag = field(&cols, 7);
    let severity = field(&cols, 11);
    let raw_message = field(&cols, 13).unwrap_or_default();
    let detail = field(&cols, 14);
    let raw_query = field(&cols, 19);
    let application_name = field(&cols, 22);

    let (message, msg_redacted) = redact_secrets(&raw_message);
    let (query, query_redacted) = match raw_query {
        Some(q) => {
            let (r, c) = redact_secrets(&q);
            (Some(r), c)
        }
        None => (None, false),
    };
    let (detail, detail_redacted) = match detail {
        Some(d) => {
            let (r, c) = redact_secrets(&d);
            (Some(r), c)
        }
        None => (None, false),
    };
    let redacted = msg_redacted || query_redacted || detail_redacted;
    // Local identity must be unique per record, not per timestamp prefix (#490):
    // the raw line hash distinguishes messages that share their first 48 chars,
    // and `read_csvlog_page` appends the byte offset so even byte-identical
    // lines inside one file produce distinct ids.
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    line.hash(&mut hasher);
    let id = format!("csvlog:{:016x}", hasher.finish());
    Some(AuditEvent {
        id,
        timestamp,
        username,
        database,
        severity,
        command_tag,
        application_name,
        client_addr,
        message,
        query,
        detail,
        redacted,
    })
}

/// Minimal CSV line splitter that understands double-quoted fields.
// cc-scan:allow DEEP_NESTING — nesting mirrors structure depth
pub fn parse_csv_line(line: &str) -> Option<Vec<String>> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                if in_quotes {
                    if chars.peek() == Some(&'"') {
                        cur.push('"');
                        chars.next();
                    } else {
                        in_quotes = false;
                    }
                } else {
                    in_quotes = true;
                }
            }
            ',' if !in_quotes => {
                cols.push(std::mem::take(&mut cur));
            }
            _ => cur.push(ch),
        }
    }
    if in_quotes {
        return None;
    }
    cols.push(cur);
    Some(cols)
}

/// Read up to `limit` newest matching events by scanning backward from EOF.
/// Never materializes the entire file into memory.
pub fn read_csvlog_page(
    path: &Path,
    filter: &AuditFilter,
    limit: usize,
    max_scan_bytes: u64,
) -> Result<AuditPage, String> {
    let mut file = File::open(path).map_err(|e| format!("cannot open audit csvlog: {e}"))?;
    let len = file
        .seek(SeekFrom::End(0))
        .map_err(|e| format!("cannot seek audit csvlog: {e}"))?;
    let scan = len.min(max_scan_bytes.max(4_096));
    let start = len.saturating_sub(scan);
    file.seek(SeekFrom::Start(start))
        .map_err(|e| format!("cannot seek audit csvlog start: {e}"))?;

    let mut buf = Vec::with_capacity(scan as usize);
    file.take(scan)
        .read_to_end(&mut buf)
        .map_err(|e| format!("cannot read audit csvlog: {e}"))?;

    // If we started mid-line, drop the partial first line.
    let text = String::from_utf8_lossy(&buf);
    let body = if start > 0 {
        text.split_once('\n').map(|(_, rest)| rest).unwrap_or("")
    } else {
        text.as_ref()
    };

    // Byte offsets make ids unique even for byte-identical lines (#490).
    let body_offset = text.len() - body.len();
    let mut cursor = start + body_offset as u64;
    let mut matched = Vec::new();
    for raw in body.split_inclusive('\n') {
        let line_start = cursor;
        cursor += raw.len() as u64;
        let line = raw.trim_end_matches('\n').trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        if let Some(mut event) = parse_postgres_csv_line(line) {
            event.id = format!("{}@{line_start}", event.id);
            if filter.matches(&event) {
                matched.push(event);
            }
        }
    }

    let truncated = start > 0 || matched.len() > limit;
    let events = if matched.len() > limit {
        matched.split_off(matched.len() - limit)
    } else {
        matched
    };

    Ok(AuditPage {
        source: AuditSourceStatus {
            kind: AuditSourceKind::PostgresCsvLog,
            path: Some(path.display().to_string()),
            pgaudit_extension_present: false,
            guidance: "Reading configured PostgreSQL CSV log (newest matching rows, bounded scan).".into(),
        },
        events,
        scanned_bytes: scan,
        truncated,
        export_warning: "Exported audit rows may still contain sensitive SQL literals. Review before sharing.".into(),
    })
}

/// Export selected events as CSV with redacted message/query fields.
pub fn export_events_csv(events: &[AuditEvent]) -> String {
    let mut out =
        String::from("timestamp,username,database,severity,command_tag,application_name,message,query,redacted\n");
    for e in events {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{}\n",
            csv_escape(e.timestamp.as_deref().unwrap_or("")),
            csv_escape(e.username.as_deref().unwrap_or("")),
            csv_escape(e.database.as_deref().unwrap_or("")),
            csv_escape(e.severity.as_deref().unwrap_or("")),
            csv_escape(e.command_tag.as_deref().unwrap_or("")),
            csv_escape(e.application_name.as_deref().unwrap_or("")),
            csv_escape(&e.message),
            csv_escape(e.query.as_deref().unwrap_or("")),
            e.redacted,
        ));
    }
    out
}

fn csv_escape(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// Default setup guidance when no source is configured.
pub fn unavailable_guidance(driver_label: &str, pgaudit_present: bool) -> String {
    let mut msg = format!(
        "No database audit source configured for {driver_label}. \
         DB Pro does not enable server logging automatically. \
         To view PostgreSQL CSV logs, set connection tag `{AUDIT_CSVLOG_TAG_PREFIX}/path/to/logfile.csv` \
         after enabling `logging_collector` and `csvlog` on the server."
    );
    if pgaudit_present {
        msg.push_str(
            " Extension `pgaudit` is installed; its records still land in the server log stream — \
             point the csvlog tag at that file.",
        );
    } else {
        msg.push_str(" Optional: install `pgaudit` (DBA-managed) for richer audit detail in the same log.");
    }
    msg
}

/// Validate that a path looks like a readable file (exists + is file).
pub fn validate_csvlog_path(path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("audit csvlog not readable: {e}"))?;
    if !meta.is_file() {
        return Err("audit csvlog path is not a file".into());
    }
    let _ = File::open(path).map_err(|e| format!("audit csvlog cannot be opened: {e}"))?;
    Ok(())
}

#[cfg(test)]
#[path = "tests/audit_tests.rs"]
mod tests;
