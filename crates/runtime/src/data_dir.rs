use std::path::PathBuf;

const LEGACY_DATA_DIR_NAME: &str = ".db-pro-data";
const PLATFORM_APP_DIR_NAME: &str = "DB Pro";

/// Resolves the directory holding the application state (`meta.db`, `secrets/`).
///
/// Precedence: `DB_PRO_DATA_DIR`, then an existing working-directory-local
/// `.db-pro-data`, then the per-user platform data directory. A bundle launched
/// through LaunchServices runs with `/` as its working directory, so a legacy
/// directory that does not already exist is never created there.
pub fn resolve_data_dir() -> PathBuf {
    let override_dir = non_empty_env("DB_PRO_DATA_DIR").map(PathBuf::from);
    let cwd = std::env::current_dir().ok();
    let legacy_exists = cwd
        .as_deref()
        .is_some_and(|dir| dir.join(LEGACY_DATA_DIR_NAME).is_dir());

    choose_data_dir(override_dir, cwd.as_deref(), legacy_exists, platform_data_dir())
}

/// Applies the data-directory precedence rule without consulting process state.
pub fn choose_data_dir(
    override_dir: Option<PathBuf>,
    cwd: Option<&std::path::Path>,
    legacy_exists: bool,
    platform_dir: Option<PathBuf>,
) -> PathBuf {
    if let Some(dir) = override_dir {
        return dir;
    }
    if legacy_exists {
        if let Some(dir) = cwd {
            return dir.join(LEGACY_DATA_DIR_NAME);
        }
    }
    if let Some(dir) = platform_dir {
        return dir;
    }
    cwd.map(|dir| dir.join(LEGACY_DATA_DIR_NAME))
        .unwrap_or_else(|| PathBuf::from(LEGACY_DATA_DIR_NAME))
}

fn platform_data_dir() -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        non_empty_env("HOME").map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join(PLATFORM_APP_DIR_NAME)
        })
    } else if cfg!(target_os = "windows") {
        non_empty_env("APPDATA").map(|appdata| PathBuf::from(appdata).join(PLATFORM_APP_DIR_NAME))
    } else {
        non_empty_env("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| non_empty_env("HOME").map(|home| PathBuf::from(home).join(".local").join("share")))
            .map(|data_root| data_root.join("db-pro"))
    }
}

fn non_empty_env(key: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(key).filter(|value| !value.is_empty())
}
