//! Local crash reports. Nothing is sent anywhere: a panic writes one file under
//! `<data_dir>/crashes/`, and the next launch can point the user at it.

use std::backtrace::Backtrace;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const CRASH_DIR: &str = "crashes";
const SEEN_MARKER: &str = ".seen";
const REPORTS_KEPT: usize = 10;
const MESSAGE_LIMIT: usize = 2_000;

/// Adds a crash report to what a panic already does.
pub fn install_crash_reporter(data_dir: PathBuf, app_version: &'static str) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|message| (*message).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let location = info.location().map(ToString::to_string).unwrap_or_default();
        let backtrace = Backtrace::force_capture().to_string();
        // Inside a panic hook there is nowhere else to report a failure.
        if let Err(error) = write_report(&data_dir, app_version, &message, &location, &backtrace) {
            eprintln!("warning: the crash report could not be written: {error}");
        }
        previous(info);
    }));
}

fn write_report(
    data_dir: &Path,
    app_version: &str,
    message: &str,
    location: &str,
    backtrace: &str,
) -> io::Result<PathBuf> {
    let directory = data_dir.join(CRASH_DIR);
    fs::create_dir_all(&directory)?;
    let now = chrono::Utc::now();
    let path = directory.join(format!("crash-{}.txt", now.format("%Y%m%dT%H%M%S%3fZ")));
    // Only the message can carry user data: the location and backtrace are source paths and
    // symbol names, so they only lose the home directory.
    let message: String = crate::logging::redact(message).chars().take(MESSAGE_LIMIT).collect();
    let report = format!(
        "DB Pro {app_version}\nOS: {} {}\nTime: {}\nLocation: {location}\nMessage: {message}\n\n{backtrace}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        now.to_rfc3339(),
    );
    fs::write(&path, without_home_dir(&report))?;
    // The report is written by now, so a failed clean-up must not be told as a failed report.
    if let Err(error) = remove_old_reports(&directory) {
        eprintln!("warning: old crash reports could not be removed: {error}");
    }
    Ok(path)
}

fn remove_old_reports(directory: &Path) -> io::Result<()> {
    for old in reports(directory)?.iter().rev().skip(REPORTS_KEPT) {
        fs::remove_file(old)?;
    }
    Ok(())
}

/// Build paths in a backtrace name the user's account.
fn without_home_dir(report: &str) -> String {
    let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"));
    match home {
        Ok(home) if home.len() > 1 => report.replace(&home, "~"),
        _ => report.to_owned(),
    }
}

/// The newest report that no earlier call has returned.
pub fn take_unseen_crash_report(data_dir: &Path) -> io::Result<Option<PathBuf>> {
    let directory = data_dir.join(CRASH_DIR);
    if !directory.is_dir() {
        return Ok(None);
    }
    let Some(newest) = reports(&directory)?.pop() else {
        return Ok(None);
    };
    let name = newest.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let marker = directory.join(SEEN_MARKER);
    match fs::read_to_string(&marker) {
        Ok(seen) if seen == name => return Ok(None),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::write(marker, name)?;
    Ok(Some(newest))
}

/// Oldest first: the names start with the time of the crash.
fn reports(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
        if name.is_some_and(|name| name.starts_with("crash-")) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
#[path = "tests/crash_tests.rs"]
mod tests;
