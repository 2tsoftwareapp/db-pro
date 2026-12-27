//! Asks GitHub whether a newer release exists. It downloads nothing and sends nothing about
//! the user; installing stays a manual step on the release page.

use std::time::Duration;

const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/2tsoftwareapp/db-pro/releases/latest";
const RELEASE_PAGE_PREFIX: &str = "https://github.com/2tsoftwareapp/db-pro/";
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableUpdate {
    pub version: String,
    pub page_url: String,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateCheckError {
    #[error("could not reach GitHub: {0}")]
    Request(#[from] reqwest::Error),
    #[error("GitHub returned a release this version cannot read")]
    UnreadableRelease,
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
}

/// `None` when `current_version` is up to date or nothing has been released yet.
pub async fn check_for_update(current_version: &str) -> Result<Option<AvailableUpdate>, UpdateCheckError> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent("db-pro")
        .build()?;
    let response = client.get(LATEST_RELEASE_URL).send().await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let release: Release = response.error_for_status()?.json().await?;
    newer_release(current_version, release)
}

fn newer_release(current_version: &str, release: Release) -> Result<Option<AvailableUpdate>, UpdateCheckError> {
    let latest = parse_version(&release.tag_name)?;
    let current = parse_version(current_version)?;
    // Precedence puts `1.0.0-beta` before `1.0.0` and ignores build metadata.
    if latest.cmp_precedence(&current).is_le() {
        return Ok(None);
    }
    if !release.html_url.starts_with(RELEASE_PAGE_PREFIX) {
        return Err(UpdateCheckError::UnreadableRelease);
    }
    Ok(Some(AvailableUpdate {
        version: release.tag_name,
        page_url: release.html_url,
    }))
}

/// `v1.2.3` or `1.2.3`, with an optional pre-release or build suffix.
fn parse_version(version: &str) -> Result<semver::Version, UpdateCheckError> {
    semver::Version::parse(version.trim_start_matches('v')).map_err(|_| UpdateCheckError::UnreadableRelease)
}

#[cfg(test)]
#[path = "tests/update_check_tests.rs"]
mod tests;
