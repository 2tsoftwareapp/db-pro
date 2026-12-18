//! Pure schema-object read-model resolution for the object workspace.

use db_pro_core::domain::connection::DriverType;
use super::*;
use lucide_icons::Icon;

pub(super) struct SchemaObjectDetails {
    pub(super) icon: Icon,
    pub(super) kind: String,
    pub(super) name: String,
    pub(super) schema: String,
    pub(super) definition: String,
    pub(super) metadata: Option<String>,
    pub(super) query: String,
}

pub(super) fn resolve_schema_object(
    driver: DriverType,
    schema: &UiSchemaSummary,
    selection: &SchemaObjectSelection,
) -> Option<SchemaObjectDetails> {
    match selection {
        SchemaObjectSelection::View(name) => {
            let view = schema.views.iter().find(|view| &view.name == name)?.clone();
            Some(SchemaObjectDetails {
                icon: Icon::Eye,
                kind: "VIEW".to_owned(),
                name: view.name.clone(),
                schema: view.schema.clone(),
                definition: view.definition,
                metadata: None,
                query: result_grid_export::select_table_snippet(driver, &view.schema, &view.name, 100),
            })
        }
        SchemaObjectSelection::Trigger(name) => {
            let trigger = schema.triggers.iter().find(|trigger| &trigger.name == name)?.clone();
            Some(SchemaObjectDetails {
                icon: Icon::Zap,
                kind: "TRIGGER".to_owned(),
                name: trigger.name,
                schema: trigger.schema,
                definition: trigger.definition.clone(),
                metadata: Some(format!(
                    "{} · {} · {}",
                    trigger.table_name, trigger.timing, trigger.event
                )),
                query: trigger.definition,
            })
        }
        SchemaObjectSelection::Function {
            name,
            identity_arguments,
        } => {
            let function = schema
                .functions
                .iter()
                .find(|function| &function.name == name && &function.identity_arguments == identity_arguments)?
                .clone();
            let display_name = if function.identity_arguments.is_empty() {
                function.name.clone()
            } else {
                format!("{}({})", function.name, function.identity_arguments)
            };
            Some(SchemaObjectDetails {
                icon: Icon::Code2,
                kind: function.routine_type,
                name: display_name,
                schema: function.schema,
                definition: function.definition.clone(),
                metadata: Some(format!(
                    "{} · {} · returns {}{}",
                    function.language,
                    function.volatility,
                    function.data_type,
                    if function.security_definer {
                        " · SECURITY DEFINER"
                    } else {
                        ""
                    }
                )),
                query: function.definition,
            })
        }
    }
}

#[cfg(test)]
#[path = "tests/schema_object_resolver_tests.rs"]
mod tests;

