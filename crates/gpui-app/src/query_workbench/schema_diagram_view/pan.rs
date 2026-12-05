use gpui_kit::gpui::{Pixels, Point};

const BASE_PAN_LIMIT: f32 = 360.;
const ZOOM_PAN_SCALE: f32 = 1650.;

pub(in crate::query_workbench) fn pan_limit_for_zoom(zoom: f32) -> f32 {
    BASE_PAN_LIMIT + (zoom - 1.0).max(0.0) * ZOOM_PAN_SCALE
}

pub(in crate::query_workbench) struct DiagramPan {
    offset: (f32, f32),
    drag_anchor: Option<(f32, f32, f32, f32)>,
    zoom: f32,
}

impl Default for DiagramPan {
    fn default() -> Self {
        Self {
            offset: (0., 0.),
            drag_anchor: None,
            zoom: 1.0,
        }
    }
}

impl DiagramPan {
    pub(super) fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom;
    }

    pub(super) fn begin(&mut self, position: Point<Pixels>) {
        self.drag_anchor = Some((position.x.as_f32(), position.y.as_f32(), self.offset.0, self.offset.1));
    }

    pub(super) fn drag(&mut self, position: Point<Pixels>) {
        let Some((start_x, start_y, offset_x, offset_y)) = self.drag_anchor else {
            return;
        };
        let limit = pan_limit_for_zoom(self.zoom);
        self.offset = (
            (offset_x + position.x.as_f32() - start_x).clamp(-limit, limit),
            (offset_y + position.y.as_f32() - start_y).clamp(-limit, limit),
        );
    }

    pub(super) fn end(&mut self) {
        self.drag_anchor = None;
    }

    pub(super) fn offset(&self) -> (f32, f32) {
        self.offset
    }

    pub(in crate::query_workbench) fn reset(&mut self) {
        self.offset = (0., 0.);
        self.end();
    }
}
