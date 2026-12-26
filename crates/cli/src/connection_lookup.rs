use db_pro_core::domain::connection::Connection;
use db_pro_runtime::DbProRuntime;

/// Resolves a connection by its id (as saved) or by an exact, case-sensitive match on its
/// saved name. Names are not guaranteed unique in the GUI, so an ambiguous name is reported
/// rather than silently picking one.
pub async fn resolve(app: &DbProRuntime, connection: &str) -> Result<Connection, String> {
    let connections = app
        .connection_api()
        .list_details()
        .await
        .map_err(|error| error.message)?;

    if let Some(found) = connections
        .iter()
        .find(|candidate| candidate.id.to_string() == connection)
    {
        return Ok(found.clone());
    }

    let mut by_name = connections
        .into_iter()
        .filter(|candidate| candidate.config.name == connection);
    match (by_name.next(), by_name.next()) {
        (Some(found), None) => Ok(found),
        (Some(_), Some(_)) => Err(format!(
            "multiple saved connections are named \"{connection}\"; use its id instead (see `db-pro connections list`)"
        )),
        (None, _) => Err(format!("no saved connection matches \"{connection}\" (id or name)")),
    }
}

#[cfg(test)]
#[path = "tests/connection_lookup_tests.rs"]
mod tests;
