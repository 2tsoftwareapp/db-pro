//! DuckDB is not compiled into the app. The official `libduckdb` is downloaded on the first
//! DuckDB connection and loaded at runtime into the function table of the
//! `loadable-extension` bindings.

use std::ffi::{c_char, c_void, CStr};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use db_pro_core::domain::error::DbError;
use duckdb::ffi;
use sha2::{Digest, Sha256};
use tokio::sync::OnceCell;

use super::api_symbols::API_SYMBOLS;

/// Must match the pinned `duckdb` / `libduckdb-sys` crate version.
const VERSION: &str = "v2.0.1";
/// Path to an already installed `libduckdb`, used instead of downloading.
pub(super) const LIBRARY_OVERRIDE_ENV: &str = "DB_PRO_DUCKDB_LIB";

static DRIVER_DIR: OnceLock<PathBuf> = OnceLock::new();
static LOADED: OnceCell<()> = OnceCell::const_new();
/// Addresses of the C API functions; the bindings copy from it during initialisation.
static API_TABLE: OnceLock<Vec<usize>> = OnceLock::new();

/// Sets where downloaded drivers are cached. The first call wins.
pub fn set_driver_dir(dir: PathBuf) {
    let _ = DRIVER_DIR.set(dir);
}

#[derive(Debug, PartialEq, Eq)]
struct Asset {
    platform: &'static str,
    library: &'static str,
    sha256: &'static str,
}

fn asset_for(os: &str, arch: &str) -> Option<Asset> {
    let (platform, library, sha256) = match (os, arch) {
        ("linux", "x86_64") => (
            "linux-amd64",
            "libduckdb.so",
            "e25502612fed533a243b61f23a2a574daad030e7e88906222a5f0ab30d06769e",
        ),
        ("linux", "aarch64") => (
            "linux-arm64",
            "libduckdb.so",
            "811e8b4d0226f5e531f583aadc798070ffb33b350e3823be563a2ebeb2c68593",
        ),
        ("macos", "x86_64") => (
            "osx-universal",
            "libduckdb.dylib",
            "9a4be5a2a31ad5bb8c92bf37f18d59b9c10a79b392d7848cabd6eb2e05837449",
        ),
        ("macos", "aarch64") => (
            "osx-universal",
            "libduckdb.dylib",
            "9a4be5a2a31ad5bb8c92bf37f18d59b9c10a79b392d7848cabd6eb2e05837449",
        ),
        ("windows", "x86_64") => (
            "windows-amd64",
            "duckdb.dll",
            "d51f23831423b82418ee1d5bae324484f9fbe4a2c2424fa5b6be3392453c62ce",
        ),
        ("windows", "aarch64") => (
            "windows-arm64",
            "duckdb.dll",
            "8b5a2b23f78f96bcf8b22204629f02f6b49e08383717338c6b5f951874d1f09e",
        ),
        _ => return None,
    };
    Some(Asset {
        platform,
        library,
        sha256,
    })
}

fn failed(message: impl std::fmt::Display) -> DbError {
    DbError::ConnectionFailed(format!("DuckDB driver: {message}"))
}

/// Downloads (once) and loads the driver. A failed attempt is retried by the next call.
pub(super) async fn ensure_driver() -> Result<(), DbError> {
    LOADED.get_or_try_init(load_driver).await.map(|_| ())
}

async fn load_driver() -> Result<(), DbError> {
    if let Some(path) = std::env::var_os(LIBRARY_OVERRIDE_ENV) {
        return load(PathBuf::from(path)).await;
    }
    let asset = asset_for(std::env::consts::OS, std::env::consts::ARCH)
        .ok_or_else(|| failed("no prebuilt library for this platform"))?;
    let dir = DRIVER_DIR
        .get()
        .ok_or_else(|| failed("driver directory is not configured"))?
        .join("duckdb")
        .join(VERSION);
    let library = dir.join(asset.library);
    if !library.is_file() {
        download(&asset, &dir).await?;
    }
    load(library).await
}

async fn download(asset: &Asset, dir: &Path) -> Result<(), DbError> {
    let url = format!(
        "https://install.duckdb.org/{VERSION}/duckdb-shared-libs-{}.tar.gz",
        asset.platform
    );
    tracing::info!(%url, "downloading DuckDB driver");
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(30))
        // Between chunks, so a slow download finishes but a stalled one fails.
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(|error| failed(format!("download failed: {error}")))?;
    let response = client
        .get(&url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| failed(format!("download failed: {error}")))?;
    let archive = response
        .bytes()
        .await
        .map_err(|error| failed(format!("download failed: {error}")))?;
    let (dir, library, sha256) = (dir.to_path_buf(), asset.library, asset.sha256);
    tokio::task::spawn_blocking(move || install(&archive, sha256, library, &dir))
        .await
        .map_err(|error| failed(format!("install task panicked: {error}")))?
}

/// Verifies the archive and extracts `library` into `dir`. The file appears only when complete.
fn install(archive: &[u8], sha256: &str, library: &str, dir: &Path) -> Result<(), DbError> {
    let actual: String = Sha256::digest(archive)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if actual != sha256 {
        return Err(failed(format!("checksum mismatch: expected {sha256}, got {actual}")));
    }
    let io = |error: std::io::Error| failed(format!("install failed: {error}"));
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    for entry in tar.entries().map_err(io)? {
        let mut entry = entry.map_err(io)?;
        let is_library = entry.header().entry_type().is_file()
            && entry
                .path()
                .map_err(io)?
                .file_name()
                .is_some_and(|name| name == library);
        if !is_library {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(io)?;
        std::fs::create_dir_all(dir).map_err(io)?;
        // Per process, so two app instances never write the same partial file.
        let partial = dir.join(format!("{library}.{}.part", std::process::id()));
        std::fs::write(&partial, bytes).map_err(io)?;
        return std::fs::rename(&partial, dir.join(library)).map_err(io);
    }
    Err(failed(format!("archive does not contain {library}")))
}

async fn load(path: PathBuf) -> Result<(), DbError> {
    tokio::task::spawn_blocking(move || load_blocking(&path))
        .await
        .map_err(|error| failed(format!("load task panicked: {error}")))?
}

unsafe extern "C" fn api_table(_info: ffi::duckdb_extension_info, _version: *const c_char) -> *const c_void {
    API_TABLE.get().map_or(std::ptr::null(), |table| table.as_ptr().cast())
}

fn load_blocking(path: &Path) -> Result<(), DbError> {
    // SAFETY: loading runs the library's initialisers; it is the checksum-verified official
    // build, or a file the user pointed to explicitly.
    let library = unsafe { libloading::Library::new(path) }
        .map_err(|error| failed(format!("cannot load {}: {error}", path.display())))?;
    // Never unloaded: the bindings keep raw pointers into it for the life of the process.
    let library: &'static libloading::Library = Box::leak(Box::new(library));

    // SAFETY: only checks that the symbol exists.
    if unsafe { library.get::<*const c_void>(b"duckdb_library_version") }.is_err() {
        return Err(failed(format!("{} is not a DuckDB library", path.display())));
    }

    let table: Vec<usize> = API_SYMBOLS
        .iter()
        .map(|name| {
            // SAFETY: only the address is read; a missing symbol stays null.
            unsafe { library.get::<*const c_void>(name.as_bytes()) }.map_or(0, |symbol| *symbol as usize)
        })
        .collect();
    let table = API_TABLE.get_or_init(|| table);
    debug_assert_eq!(table.len(), API_SYMBOLS.len());

    let access = ffi::duckdb_extension_access {
        set_error: None,
        get_database: None,
        get_api: Some(api_table),
    };
    // SAFETY: the table is `duckdb_ext_api_v1` (only function pointers, in `API_SYMBOLS` order)
    // and `get_api` is the only member the initialiser uses.
    let initialised = unsafe { ffi::duckdb_rs_extension_api_init(std::ptr::null_mut(), &access, VERSION) };
    if initialised != Ok(true) {
        return Err(failed("cannot initialise the C API"));
    }
    // SAFETY: the API was just initialised; the version string is static inside the library.
    let found = unsafe { CStr::from_ptr(ffi::duckdb_library_version()) }.to_string_lossy();
    if found != VERSION {
        return Err(failed(format!("expected {VERSION}, found {found}")));
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/driver_tests.rs"]
mod tests;
