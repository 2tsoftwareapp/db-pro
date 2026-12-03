pub(super) const DEFAULT_ZOOM: f32 = 1.0;
pub(super) const MIN_ZOOM: f32 = 0.75;
pub(super) const MAX_ZOOM: f32 = 1.5;

pub(super) fn adjust_zoom(current: f32, delta: f32) -> f32 {
    (current + delta).clamp(MIN_ZOOM, MAX_ZOOM)
}

pub(super) fn scroll_zoom(current: f32, scroll_y: f32) -> f32 {
    adjust_zoom(current, -scroll_y * 0.005)
}
