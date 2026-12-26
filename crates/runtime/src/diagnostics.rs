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

    zip.start_file("diagnostics.json", options)?;
    zip.write_all(diagnostics_metadata_json(app_version).as_bytes())
        .map_err(DiagnosticsBundleError::Write)?;

    let log_dir = data_dir.join(LOG_DIR_NAME);
    if log_dir.is_dir() {
        for entry in fs::read_dir(&log_dir).map_err(DiagnosticsBundleError::ReadLogs)? {
            let entry = entry.map_err(DiagnosticsBundleError::ReadLogs)?;
            if !entry.file_type().map_err(DiagnosticsBundleError::ReadLogs)?.is_file() {
                continue;
            }
            let contents = fs::read(entry.path()).map_err(DiagnosticsBundleError::ReadLogs)?;
            zip.start_file(format!("logs/{}", entry.file_name().to_string_lossy()), options)?;
            zip.write_all(&contents).map_err(DiagnosticsBundleError::Write)?;
        }
    }

    zip.finish()?;
    Ok(())
}

fn diagnostics_metadata_json(app_version: &str) -> String {
    format!(
        "{{\n  \"app_version\": \"{}\",\n  \"os\": \"{}\",\n  \"arch\": \"{}\",\n  \"generated_at\": \"{}\"\n}}\n",
        app_version,
        std::env::consts::OS,
        std::env::consts::ARCH,
        chrono::Utc::now().to_rfc3339(),
    )
}

#[cfg(test)]
#[path = "tests/diagnostics_tests.rs"]
mod tests;
