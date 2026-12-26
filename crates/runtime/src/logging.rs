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
fn redact(line: &str) -> String {
    let uri_redacted = uri_credential_pattern().replace_all(line, "$scheme$user:[REDACTED]@");
    key_value_pattern()
        .replace_all(&uri_redacted, "$key$sep[REDACTED]$closing_quote")
        .into_owned()
}

fn uri_credential_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?P<scheme>[a-zA-Z][\w+.-]*://)(?P<user>[^:/@\s]+):[^@\s]+@").expect("valid regex")
    })
}

fn key_value_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(concat!(
            r#"(?i)(?P<key>password|passwd|passphrase|secret|api[_-]?key|access[_-]?key|token|authorization)"#,
            r#"(?P<sep>\s*[:=]\s*"?)[^"\n,}]+(?P<closing_quote>"?)"#,
        ))
        .expect("valid regex")
    })
}

#[cfg(test)]
#[path = "tests/logging_tests.rs"]
mod tests;
