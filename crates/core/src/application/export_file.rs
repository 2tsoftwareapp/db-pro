//! A file that appears under its final name only once it is complete.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::application::export_stream::ExportSummary;
use crate::application::result_export::{ExportCell, ExportColumn};
use crate::application::result_writer::{ExportSettings, ResultWriter};
use crate::domain::error::DbError;

/// Writes beside the destination and moves the result into place on [`ExportFile::publish`].
/// Dropping it unpublished removes what was written and leaves an existing file as it was.
pub struct ExportFile {
    out: Option<BufWriter<File>>,
    partial: PathBuf,
    destination: PathBuf,
    replace: bool,
    bytes: u64,
}

impl ExportFile {
    pub fn create(destination: &Path, replace: bool) -> Result<Self, DbError> {
        let name = destination
            .file_name()
            .ok_or_else(|| DbError::Validation("Choose a file name for the export.".to_owned()))?;
        if !replace && destination.exists() {
            return Err(already_exists(destination));
        }
        // Following a link keeps it a link and replaces the file it points at.
        let destination = fs::canonicalize(destination).unwrap_or_else(|_| destination.to_path_buf());
        if destination.is_dir() {
            return Err(DbError::Validation(format!("{} is a folder.", destination.display())));
        }
        let partial = destination.with_file_name(format!(
            ".{}.{}.partial",
            name.to_string_lossy(),
            uuid::Uuid::new_v4().simple()
        ));
        let file = File::options()
            .write(true)
            .create_new(true)
            .open(&partial)
            .map_err(|error| file_error(&destination, &error))?;
        Ok(Self {
            out: Some(BufWriter::new(file)),
            partial,
            destination,
            replace,
            bytes: 0,
        })
    }

    /// Moves the finished file into place and returns its size.
    pub fn publish(mut self) -> Result<u64, DbError> {
        let publish = |this: &mut Self| -> io::Result<()> {
            if let Some(out) = this.out.take() {
                out.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
            }
            Ok(())
        };
        publish(&mut self).map_err(|error| file_error(&self.destination, &error))?;
        if !self.replace && self.destination.exists() {
            return Err(already_exists(&self.destination));
        }
        // On Windows `rename` fails rather than overwrite an existing destination, even when
        // the caller already agreed to replace it; Unix's rename already does this atomically.
        if self.replace && cfg!(windows) && self.destination.exists() {
            fs::remove_file(&self.destination).map_err(|error| file_error(&self.destination, &error))?;
        }
        fs::rename(&self.partial, &self.destination).map_err(|error| file_error(&self.destination, &error))?;
        Ok(self.bytes)
    }
}

impl Write for ExportFile {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let out = self.out.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        let written = out.write(buffer)?;
        self.bytes += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.as_mut().map_or(Ok(()), Write::flush)
    }
}

impl Drop for ExportFile {
    fn drop(&mut self) {
        self.out = None;
        match fs::remove_file(&self.partial) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                tracing::warn!(%error, "an unfinished export file could not be removed");
            }
            _ => {}
        }
    }
}

fn already_exists(path: &Path) -> DbError {
    DbError::Validation(format!("{} already exists.", path.display()))
}

fn file_error(path: &Path, error: &io::Error) -> DbError {
    DbError::Internal(format!("Could not write {}: {error}", path.display()))
}

/// Writes rows that are already in memory; the file appears only when all of them are in it.
pub fn write_rows_to_file<'a>(
    path: &Path,
    replace: bool,
    columns: &[ExportColumn<'a>],
    rows: impl IntoIterator<Item = Vec<ExportCell<'a>>>,
    settings: ExportSettings,
) -> Result<ExportSummary, DbError> {
    let mut writer = ResultWriter::begin(ExportFile::create(path, replace)?, columns, settings)?;
    for row in rows {
        writer.row(&row)?;
    }
    let rows = writer.rows();
    let bytes = writer.finish()?.publish()?;
    Ok(ExportSummary { rows, bytes })
}

#[cfg(test)]
#[path = "tests/export_file_tests.rs"]
mod tests;
