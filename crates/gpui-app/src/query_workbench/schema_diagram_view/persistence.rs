use db_pro_protocol::{RequestId, UiCommand, UiEvent};

use super::layout::DiagramLayout;
use super::QueryWorkbench;

impl QueryWorkbench {
    pub(in crate::query_workbench) fn open_schema_diagram(&mut self, schema: String, table: String) {
        self.schema_diagram_focus = Some((schema.clone(), table.clone()));
        self.schema_diagram_zoom = 1.0;
        self.schema_diagram_pan.reset();
        self.schema_diagram_nodes.end_drag();
        self.schema_diagram_error = None;
        self.schema_diagram_selected_edge = None;

        let request_id = self.bridge.next_request_id();
        self.schema_diagram_layout_load_request = Some((request_id, (schema.clone(), table.clone())));
        let command = UiCommand::LoadSchemaDiagramLayout {
            request_id,
            connection_id: self.connection.id.clone(),
            schema,
            focus_table: table,
        };
        if let Err(error) = self.bridge.send(command) {
            self.schema_diagram_layout_load_request = None;
            self.schema_diagram_error = Some(format!("Could not load saved diagram layout: {error}"));
        }
    }

    pub(in crate::query_workbench) fn finish_schema_diagram_drag(&mut self) {
        if !self.schema_diagram_nodes.end_drag() {
            return;
        }
        let Some((schema, table)) = self.schema_diagram_focus.clone() else {
            return;
        };
        let Some(summary) = self.active_tab().query_schema.summary.as_ref() else {
            return;
        };
        let Some(mut layout) = DiagramLayout::build(summary, &schema, &table) else {
            return;
        };
        self.schema_diagram_nodes.restore(summary, &mut layout);
        let positions_json = match super::node_drag::DiagramNodeLayout::positions_json(summary, &layout) {
            Ok(json) => json,
            Err(error) => {
                self.schema_diagram_error = Some(format!("Could not save diagram layout: {error}"));
                return;
            }
        };

        let request_id = self.bridge.next_request_id();
        self.schema_diagram_layout_save_request = Some(request_id);
        self.schema_diagram_error = None;
        if let Err(error) = self.bridge.send(UiCommand::SaveSchemaDiagramLayout {
            request_id,
            connection_id: self.connection.id.clone(),
            schema,
            focus_table: table,
            positions_json,
        }) {
            self.schema_diagram_layout_save_request = None;
            self.schema_diagram_error = Some(format!("Could not save diagram layout: {error}"));
        }
    }

    pub(in crate::query_workbench) fn on_schema_diagram_layout_event(&mut self, event: &UiEvent) -> bool {
        match event {
            UiEvent::SchemaDiagramLayoutLoaded {
                request_id,
                positions_json,
            } => self.apply_loaded_layout(*request_id, positions_json.as_deref()),
            UiEvent::SchemaDiagramLayoutSaved { request_id }
                if self.schema_diagram_layout_save_request == Some(*request_id) =>
            {
                self.schema_diagram_layout_save_request = None;
                self.schema_diagram_error = None;
                true
            }
            UiEvent::QueryFailed { request_id, message } => self.apply_layout_failure(*request_id, message),
            _ => false,
        }
    }

    fn apply_loaded_layout(&mut self, request_id: RequestId, positions_json: Option<&str>) -> bool {
        let Some((expected_request, focus)) = self.schema_diagram_layout_load_request.take() else {
            return false;
        };
        if expected_request != request_id {
            self.schema_diagram_layout_load_request = Some((expected_request, focus));
            return false;
        }
        if self.schema_diagram_focus.as_ref() != Some(&focus) {
            return true;
        }
        if let Some(json) = positions_json {
            if let Some(summary) = self.tabs[self.active_tab_index].query_schema.summary.as_ref() {
                self.schema_diagram_nodes
                    .restore_saved((&focus.0, &focus.1), summary, json);
            }
        }
        self.schema_diagram_error = None;
        true
    }

    fn apply_layout_failure(&mut self, request_id: RequestId, message: &str) -> bool {
        if self
            .schema_diagram_layout_load_request
            .as_ref()
            .is_some_and(|(expected, _)| *expected == request_id)
        {
            self.schema_diagram_layout_load_request = None;
            self.schema_diagram_error = Some(format!("Could not load saved diagram layout: {message}"));
            return true;
        }
        if self.schema_diagram_layout_save_request == Some(request_id) {
            self.schema_diagram_layout_save_request = None;
            self.schema_diagram_error = Some(format!("Could not save diagram layout: {message}"));
            return true;
        }
        false
    }
}
