use super::super::*;
use super::translate_map::runtime_request_id;

pub(super) fn translate_schema_diagram_layout_command(command: UiCommand) -> Option<RuntimeCommand> {
    match command {
        UiCommand::LoadSchemaDiagramLayout {
            request_id,
            connection_id,
            schema,
            focus_table,
        } => Some(RuntimeCommand::LoadSchemaDiagramLayout {
            request_id: runtime_request_id(request_id),
            connection_id,
            schema,
            focus_table,
        }),
        UiCommand::SaveSchemaDiagramLayout {
            request_id,
            connection_id,
            schema,
            focus_table,
            positions_json,
        } => Some(RuntimeCommand::SaveSchemaDiagramLayout {
            request_id: runtime_request_id(request_id),
            connection_id,
            schema,
            focus_table,
            positions_json,
        }),
        _ => None,
    }
}
