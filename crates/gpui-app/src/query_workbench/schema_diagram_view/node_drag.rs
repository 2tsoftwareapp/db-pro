use std::collections::HashMap;

use db_pro_protocol::UiSchemaSummary;
use gpui_kit::gpui::{Pixels, Point};
use serde::Deserialize;

use super::layout::{DiagramLayout, CANVAS_HEIGHT, CANVAS_WIDTH, NODE_HEIGHT, NODE_WIDTH};

type DiagramNodeKey = (String, String, String, String);
type Position = (f32, f32);

#[derive(Deserialize)]
struct SavedPosition {
    schema: String,
    table: String,
    x: f32,
    y: f32,
}

struct DragAnchor {
    key: DiagramNodeKey,
    pointer: Position,
    node: Position,
    zoom: f32,
}

#[derive(Default)]
pub(in crate::query_workbench) struct DiagramNodeLayout {
    positions: HashMap<DiagramNodeKey, Position>,
    drag: Option<DragAnchor>,
}

impl DiagramNodeLayout {
    pub(super) fn restore(&self, summary: &UiSchemaSummary, layout: &mut DiagramLayout) {
        let focus = &summary.table_details[layout.focus_index];
        for node in &mut layout.nodes {
            let table = &summary.table_details[node.table_index];
            let key = (
                focus.schema.clone(),
                focus.name.clone(),
                table.schema.clone(),
                table.name.clone(),
            );
            if let Some(&(x, y)) = self.positions.get(&key) {
                node.x = x;
                node.y = y;
            }
        }
    }

    pub(super) fn restore_saved(&mut self, focus: (&str, &str), summary: &UiSchemaSummary, positions_json: &str) {
        if let Ok(positions) = serde_json::from_str::<Vec<SavedPosition>>(positions_json) {
            for position in positions {
                self.insert_position(focus, (&position.schema, &position.table), [position.x, position.y]);
            }
            return;
        }

        let Ok(legacy_positions) = serde_json::from_str::<HashMap<String, [f32; 2]>>(positions_json) else {
            return;
        };
        for table in &summary.table_details {
            let legacy_key = format!("{}.{}", table.schema, table.name);
            if let Some([x, y]) = legacy_positions.get(&legacy_key) {
                self.insert_position(focus, (&table.schema, &table.name), [*x, *y]);
            }
        }
    }

    fn insert_position(&mut self, focus: (&str, &str), table: (&str, &str), position: [f32; 2]) {
        let [x, y] = position;
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        self.positions.insert(
            (
                focus.0.to_owned(),
                focus.1.to_owned(),
                table.0.to_owned(),
                table.1.to_owned(),
            ),
            (
                x.clamp(0., CANVAS_WIDTH - NODE_WIDTH),
                y.clamp(0., CANVAS_HEIGHT - NODE_HEIGHT),
            ),
        );
    }

    pub(super) fn positions_json(
        summary: &UiSchemaSummary,
        layout: &DiagramLayout,
    ) -> Result<String, serde_json::Error> {
        let positions = layout.nodes.iter().map(|node| {
            let table = &summary.table_details[node.table_index];
            serde_json::json!({
                "schema": table.schema,
                "table": table.name,
                "x": node.x,
                "y": node.y,
            })
        });
        serde_json::to_string(&positions.collect::<Vec<_>>())
    }

    pub(super) fn begin_drag(
        &mut self,
        focus: (&str, &str),
        table: (&str, &str),
        pointer: Point<Pixels>,
        node: Position,
        zoom: f32,
    ) {
        self.drag = Some(DragAnchor {
            key: (
                focus.0.to_owned(),
                focus.1.to_owned(),
                table.0.to_owned(),
                table.1.to_owned(),
            ),
            pointer: (pointer.x.as_f32(), pointer.y.as_f32()),
            node,
            zoom,
        });
    }

    pub(super) fn drag(&mut self, pointer: Point<Pixels>) -> bool {
        let Some(anchor) = &self.drag else {
            return false;
        };
        let x = anchor.node.0 + (pointer.x.as_f32() - anchor.pointer.0) / anchor.zoom;
        let y = anchor.node.1 + (pointer.y.as_f32() - anchor.pointer.1) / anchor.zoom;
        let position = (
            x.clamp(0., CANVAS_WIDTH - NODE_WIDTH),
            y.clamp(0., CANVAS_HEIGHT - NODE_HEIGHT),
        );
        self.positions.insert(anchor.key.clone(), position);
        true
    }

    pub(in crate::query_workbench) fn end_drag(&mut self) -> bool {
        let was_dragging = self.drag.is_some();
        self.drag = None;
        was_dragging
    }
}
