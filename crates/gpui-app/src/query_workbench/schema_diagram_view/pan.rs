use gpui_kit::gpui::{Pixels, Point};

const PAN_LIMIT: f32 = 360.;

#[derive(Default)]
pub(in crate::query_workbench) struct DiagramPan {
    offset: (f32, f32),
    drag_anchor: Option<(f32, f32, f32, f32)>,
}

impl DiagramPan {
    pub(super) fn begin(&mut self, position: Point<Pixels>) {
        self.drag_anchor = Some((position.x.as_f32(), position.y.as_f32(), self.offset.0, self.offset.1));
    }

    pub(super) fn drag(&mut self, position: Point<Pixels>) {
        let Some((start_x, start_y, offset_x, offset_y)) = self.drag_anchor else {
            return;
        };
        self.offset = (
            (offset_x + position.x.as_f32() - start_x).clamp(-PAN_LIMIT, PAN_LIMIT),
            (offset_y + position.y.as_f32() - start_y).clamp(-PAN_LIMIT, PAN_LIMIT),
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
