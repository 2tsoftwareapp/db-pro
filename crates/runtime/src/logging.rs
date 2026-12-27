//! Rolling, redacted file logging under `<data_dir>/logs/`, plus building a
//! "Diagnostics Bundle" zip from those logs for support requests.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use thiserror::Error;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, EnvFilter, Layer};

const LOG_DIR_NAME: &str = "logs";
const LOG_FILE_PREFIX: &str = "db-pro.log";
/// `tracing-appender` only bounds retention by file count; this bounds it by
/// total size too, since a single verbose day can otherwise exceed it.
const MAX_LOG_FILES: usize = 7;
const MAX_TOTAL_LOG_BYTES: u64 = 50 * 1024 * 1024;

/// Holds the background logging worker alive; drop it only at process exit so
/// buffered log lines are flushed first.
pub struct LoggingGuard(#[allow(dead_code)] WorkerGuard);

#[derive(Debug, Error)]
pub enum LoggingInitError {
    #[error("could not create the log directory: {0}")]
    CreateDir(io::Error),
    #[error("could not open the rolling log file: {0}")]
    OpenAppender(#[from] tracing_appender::rolling::InitError),
}

/// Initializes a daily-rotating, redacting file logger under
/// `<data_dir>/logs/`, and installs it as the global `tracing` subscriber
/// alongside the usual stdout output. Returns a guard that must be kept
/// alive for the life of the process; dropping it early stops the file
/// writer from flushing buffered lines.
pub fn init_logging(data_dir: &Path, env_filter: &str) -> Result<LoggingGuard, LoggingInitError> {
    let log_dir = data_dir.join(LOG_DIR_NAME);
    fs::create_dir_all(&log_dir).map_err(LoggingInitError::CreateDir)?;
    enforce_log_retention(&log_dir, MAX_LOG_FILES, MAX_TOTAL_LOG_BYTES);

    let appender: RollingFileAppender = tracing_appender::rolling::Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix(LOG_FILE_PREFIX)
        .max_log_files(MAX_LOG_FILES)
        .build(&log_dir)?;
    let (non_blocking, guard) = tracing_appender::non_blocking(RedactingWriter::new(appender));

    let stdout_layer = fmt::layer().with_filter(EnvFilter::new(env_filter));
    let file_layer = fmt::layer()
        .with_writer(non_blocking)
        .with_ansi(false)
        .with_filter(EnvFilter::new(env_filter));
    let _ = tracing_subscriber::registry()
        .with(stdout_layer)
        .with(file_layer)
        .try_init();

    Ok(LoggingGuard(guard))
}

/// Deletes the oldest files in `dir` until at most `max_files` remain and
/// their combined size is at most `max_total_bytes`.
fn enforce_log_retention(dir: &Path, max_files: usize, max_total_bytes: u64) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut files: Vec<(PathBuf, std::time::SystemTime, u64)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            if !metadata.is_file() {
                return None;
            }
            let modified = metadata.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            Some((entry.path(), modified, metadata.len()))
        })
        .collect();
    files.sort_by_key(|(_, modified, _)| *modified);

    let mut total_bytes: u64 = files.iter().map(|(_, _, size)| size).sum();
    while files.len() > max_files || total_bytes > max_total_bytes {
        let Some((path, _, size)) = files.first().cloned() else {
            break;
        };
        if fs::remove_file(&path).is_ok() {
            total_bytes = total_bytes.saturating_sub(size);
        }
        files.remove(0);
    }
}

/// Wraps a writer, scrubbing credentials/secrets from each write before it
/// reaches disk. `tracing_subscriber`'s fmt layer writes one formatted line
/// per call, so redaction per-`write` call is sufficient.
struct RedactingWriter<W> {
    inner: W,
}

impl<W> RedactingWriter<W> {
    fn new(inner: W) -> Self {
        Self { inner }
    }
}

impl<W: Write> Write for RedactingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(buf);
        let redacted = redact(&text);
        self.inner.write_all(redacted.as_bytes())?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// Replaces credentials embedded in a log line with `[REDACTED]`: connection
/// URI passwords (`scheme://user:PASSWORD@host`) and `key=value`/`key: value`
/// pairs whose key names a password, token, secret, passphrase, or API key.
pub(crate) fn redact(line: &str) -> String {
    let uri_redacted = uri_credential_pattern().replace_all(line, "$scheme$user:[REDACTED]@");
    redact_key_values(&uri_redacted)
}

/// Replaces the value after every secret-looking key, leaving the rest of the line.
fn redact_key_values(line: &str) -> String {
    let mut redacted = String::with_capacity(line.len());
    let mut copied = 0;
    for key in key_pattern().find_iter(line) {
        // A key name inside an already redacted value is part of that secret.
        if key.start() < copied {
            continue;
        }
        let Some(value) = secret_value(&line[key.end()..]) else {
            continue;
        };
        redacted.push_str(&line[copied..key.end() + value.start]);
        redacted.push_str("[REDACTED]");
        copied = key.end() + value.end;
    }
    redacted.push_str(&line[copied..]);
    redacted
}

/// The byte range of the secret at the start of `rest`, the text following a key's separator.
fn secret_value(rest: &str) -> Option<std::ops::Range<usize>> {
    if let Some(found) = quoted_value_pattern().captures(rest) {
        return found
            .name("double")
            .or_else(|| found.name("single"))
            .map(|value| value.range());
    }
    if let Some(token) = auth_scheme_pattern()
        .captures(rest)
        .and_then(|found| found.name("token"))
    {
        return Some(token.range());
    }
    // An unquoted value may contain spaces, so it only ends at a hard delimiter or where the
    // next `key=value` pair starts.
    let start = usize::from(rest.starts_with(['"', '\'']));
    let value = &rest[start..];
    let mut end = value.find(['"', ',', '}', '\n', '\r']).unwrap_or(value.len());
    if let Some(next_pair) = next_pair_pattern().find(&value[..end]) {
        end = next_pair.start();
    }
    let end = value[..end].trim_end().len();
    (end > 0).then_some(start..start + end)
}

fn static_regex<'a>(cell: &'a OnceLock<Regex>, pattern: &str) -> &'a Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

fn key_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    static_regex(
        &PATTERN,
        concat!(
            r#"(?i)(?:password|passwd|passphrase|secret|api[_-]?key|access[_-]?key|token|authorization)"#,
            // The optional quote covers JSON keys: `"password": "..."`.
            r#"["']?\s*[:=]\s*"#,
        ),
    )
}

fn quoted_value_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    static_regex(
        &PATTERN,
        r#"^(?:"(?P<double>(?:\\.|[^"\\\n])+)"|'(?P<single>(?:\\.|[^'\\\n])+)')"#,
    )
}

fn auth_scheme_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    static_regex(&PATTERN, r#"(?i)^["']?(?:bearer|basic)[ \t]+(?P<token>[^\s"',;}]+)"#)
}

fn next_pair_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    static_regex(&PATTERN, r"(?:\s+|\s*[;&]\s*)[A-Za-z_][\w.-]*(?: Id)?=")
}

fn uri_credential_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?P<scheme>[a-zA-Z][\w+.-]*://)(?P<user>[^:/@\s]+):[^@\s]+@").expect("valid regex")
    })
}

#[cfg(test)]
#[path = "tests/logging_tests.rs"]
mod tests;
