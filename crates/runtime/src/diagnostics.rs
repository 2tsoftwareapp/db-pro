//! Builds a "Diagnostics Bundle" zip for support requests: recent rotated
//! logs plus app/OS metadata. Never includes `secrets/` or any credential.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use thiserror::Error;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const LOG_DIR_NAME: &str = "logs";

#[derive(Debug, Error)]
pub enum DiagnosticsBundleError {
    #[error("could not read the logs directory: {0}")]
    ReadLogs(io::Error),
    #[error("could not create the bundle file: {0}")]
    CreateBundle(io::Error),
    #[error("could not write to the bundle: {0}")]
    Write(io::Error),
    #[error("could not write to the bundle: {0}")]
    Zip(#[from] zip::result::ZipError),
}

/// Writes a `.zip` at `bundle_path` containing every file under
/// `<data_dir>/logs/` and a `diagnostics.json` with `app_version` (the
/// caller's own `env!("CARGO_PKG_VERSION")`, since that macro resolves to
/// whichever crate calls it) and OS info. Reads nothing outside `logs/`, so
/// `secrets/` and other app data are never included.
pub fn build_diagnostics_bundle(
    data_dir: &Path,
    bundle_path: &Path,
    app_version: &str,
) -> Result<(), DiagnosticsBundleError> {
    let file = fs::File::create(bundle_path).map_err(DiagnosticsBundleError::CreateBundle)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default();

    // The user may save the bundle inside `logs/`; it must not be copied into itself.
    let bundle_canonical = bundle_path
        .canonicalize()
        .map_err(DiagnosticsBundleError::CreateBundle)?;
    let log_dir = data_dir.join(LOG_DIR_NAME);
    let mut skipped = Vec::new();
    if log_dir.is_dir() {
        for entry in fs::read_dir(&log_dir).map_err(DiagnosticsBundleError::ReadLogs)? {
            let entry = entry.map_err(DiagnosticsBundleError::ReadLogs)?;
            if !entry.file_type().map_err(DiagnosticsBundleError::ReadLogs)?.is_file() {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            match open_log(&path, &bundle_canonical).map_err(DiagnosticsBundleError::ReadLogs)? {
                LogFile::Open(mut log) => {
                    zip.start_file(format!("logs/{name}"), options)?;
                    io::copy(&mut log, &mut zip).map_err(DiagnosticsBundleError::Write)?;
                }
                LogFile::Gone => skipped.push(name),
                LogFile::Bundle => {}
            }
        }
    }

    // Written last, so that it can say which logs are missing from the bundle.
    zip.start_file("diagnostics.json", options)?;
    zip.write_all(diagnostics_metadata_json(app_version, &skipped)?.as_bytes())
        .map_err(DiagnosticsBundleError::Write)?;
    zip.finish()?;
    Ok(())
}

enum LogFile {
    Open(fs::File),
    /// Rotated away after the directory was listed: that must not fail the whole export.
    Gone,
    /// The bundle being written.
    Bundle,
}

fn open_log(path: &Path, bundle: &Path) -> io::Result<LogFile> {
    let open = || {
        if path.canonicalize()? == bundle {
            return Ok(LogFile::Bundle);
        }
        fs::File::open(path).map(LogFile::Open)
    };
    open().or_else(|error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => Ok(LogFile::Gone),
        _ => Err(error),
    })
}

fn diagnostics_metadata_json(app_version: &str, skipped: &[String]) -> Result<String, DiagnosticsBundleError> {
    serde_json::to_string_pretty(&serde_json::json!({
        "app_version": app_version,
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "generated_at": chrono::Utc::now().to_rfc3339(),
        "skipped_logs": skipped,
    }))
    .map_err(|error| DiagnosticsBundleError::Write(error.into()))
}

#[cfg(test)]
#[path = "tests/diagnostics_tests.rs"]
mod tests;
