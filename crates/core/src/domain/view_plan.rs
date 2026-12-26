//! SQL previews for redefining a view/materialized view and refreshing a
//! materialized view, shared by the desktop client (screen 13, "View and
//! Materialized View").

use crate::application::ObjectMutationService;
use crate::domain::object_mutation::{
    MutationOptions, ObjectAction, ObjectDefinition, ObjectMutationRequest, ViewDefinition,
};

fn driver_is_postgres(driver: &str) -> bool {
    let driver = driver.to_ascii_lowercase();
    driver.contains("postgres") || driver == "pg"
}

/// Database-returned view definitions (and SQL a person typed out of habit) commonly end
/// with a statement terminator; the DDL builder's guardrail rejects any embedded `;` as
/// multi-statement smuggling, so only a single trailing one is removed here.
fn strip_trailing_semicolon(select_sql: &str) -> &str {
    select_sql.strip_suffix(';').map_or(select_sql, str::trim_end)
}

pub struct ViewDefinitionPlanRequest<'a> {
    pub schema: &'a str,
    pub name: &'a str,
    pub select_sql: &'a str,
    pub materialized: bool,
    pub driver: &'a str,
}

/// Redefines an existing view or materialized view. PostgreSQL plain views use
/// `CREATE OR REPLACE VIEW`; every other case (SQLite, or any materialized
/// view) is `DROP` + `CREATE`, since neither dialect supports replacing those
/// in place.
pub fn plan_view_definition(request: ViewDefinitionPlanRequest<'_>) -> Result<String, String> {
    let schema = request.schema.trim();
    let name = request.name.trim();
    let select_sql = strip_trailing_semicolon(request.select_sql.trim());
    if schema.is_empty() || name.is_empty() {
        return Err("Schema and view name are required".to_owned());
    }
    if select_sql.is_empty() {
        return Err("Enter the view's SELECT statement".to_owned());
    }
    let def = ViewDefinition {
        schema: schema.to_owned(),
        name: name.to_owned(),
        select_sql: select_sql.to_owned(),
        materialized: request.materialized,
        replace: !request.materialized && driver_is_postgres(request.driver),
        concurrently: false,
    };
    plan(ObjectMutationRequest {
        action: ObjectAction::Alter,
        target: None,
        definition: if request.materialized {
            ObjectDefinition::MaterializedView(def)
        } else {
            ObjectDefinition::View(def)
        },
        options: MutationOptions::default(),
        driver: request.driver.to_owned(),
    })
}

pub struct RefreshMaterializedViewPlanRequest<'a> {
    pub schema: &'a str,
    pub name: &'a str,
    pub concurrently: bool,
    pub driver: &'a str,
}

/// `REFRESH MATERIALIZED VIEW [CONCURRENTLY]`. The caller must already have
/// checked that `concurrently` is actually allowed (a qualifying `UNIQUE`
/// index and a populated view) — this only builds the statement text.
pub fn plan_refresh_materialized_view(request: RefreshMaterializedViewPlanRequest<'_>) -> Result<String, String> {
    let schema = request.schema.trim();
    let name = request.name.trim();
    if schema.is_empty() || name.is_empty() {
        return Err("Schema and materialized view name are required".to_owned());
    }
    plan(ObjectMutationRequest {
        action: ObjectAction::Refresh,
        target: None,
        definition: ObjectDefinition::MaterializedView(ViewDefinition {
            schema: schema.to_owned(),
            name: name.to_owned(),
            select_sql: String::new(),
            materialized: true,
            replace: false,
            concurrently: request.concurrently,
        }),
        options: MutationOptions::default(),
        driver: request.driver.to_owned(),
    })
}

fn plan(request: ObjectMutationRequest) -> Result<String, String> {
    let preview = ObjectMutationService::plan_for_driver(&request).map_err(|error| error.to_string())?;
    if let Some(reason) = preview.unsupported_reason {
        return Err(reason);
    }
    let mut sql = preview.statements.join(";\n");
    if !sql.is_empty() {
        sql.push(';');
    }
    Ok(sql)
}

#[cfg(test)]
#[path = "tests/view_plan_tests.rs"]
mod tests;
