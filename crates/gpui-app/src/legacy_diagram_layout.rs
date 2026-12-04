use std::collections::HashMap;
use std::path::PathBuf;

use db_pro_runtime::SchemaDiagramLayoutApi;
use serde::Deserialize;

const LEGACY_STORAGE_KEY: &str = "dbpro.native.er-layouts-v1";

#[derive(Deserialize)]
struct LegacySnapshot {
    #[serde(default)]
    positions: HashMap<String, [f32; 2]>,
}

pub async fn import(api: &SchemaDiagramLayoutApi) -> Result<usize, String> {
    let Some(path) = legacy_storage_file() else {
        return Ok(0);
    };
    let contents = match std::fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(format!("read {}: {error}", path.display())),
    };
    let app_state: HashMap<String, String> =
        ron::from_str(&contents).map_err(|error| format!("parse {}: {error}", path.display()))?;
    let Some(layouts_json) = app_state.get(LEGACY_STORAGE_KEY) else {
        return Ok(0);
    };
    let layouts: HashMap<String, LegacySnapshot> =
        serde_json::from_str(layouts_json).map_err(|error| format!("parse legacy ER layouts: {error}"))?;

    let mut imported = 0;
    for (connection_id, snapshot) in layouts {
        if snapshot.positions.is_empty() {
            continue;
        }
        let positions_json = serde_json::to_string(&snapshot.positions)
            .map_err(|error| format!("serialize legacy ER positions: {error}"))?;
        api.import_legacy_positions(&connection_id, &positions_json)
            .await
            .map_err(|error| {
                format!(
                    "import legacy ER layout for connection {connection_id}: {}",
                    error.message
                )
            })?;
        imported += 1;
    }
    Ok(imported)
}

#[cfg(target_os = "linux")]
pub(crate) fn legacy_storage_file() -> Option<PathBuf> {
    let data_dir = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
    Some(data_dir.join("dbpro/app.ron"))
}

#[cfg(target_os = "macos")]
pub(crate) fn legacy_storage_file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/DB-Pro/app.ron"))
}

#[cfg(target_os = "windows")]
pub(crate) fn legacy_storage_file() -> Option<PathBuf> {
    let roaming = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("AppData/Roaming")))?;
    Some(roaming.join("DB Pro/data/app.ron"))
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub(crate) fn legacy_storage_file() -> Option<PathBuf> {
    None
}
