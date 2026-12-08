use super::finite_nonnegative;

/// Presentation chosen for a requested side panel at the current parent width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelPresentation {
    Inline,
    Collapsed,
    Overlay,
}

/// Widths and presentation resolved by [`PanelPolicy`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelMetrics {
    pub presentation: PanelPresentation,
    pub primary_width: f32,
    pub panel_width: f32,
}

/// Pure sizing policy for a primary surface and an optional side panel.
#[derive(Clone, Copy, Debug)]
pub struct PanelPolicy {
    primary_min_width: f32,
    panel_min_width: f32,
    max_panel_fraction: f32,
}

impl PanelPolicy {
    pub fn new(primary_min_width: f32, panel_min_width: f32) -> Self {
        Self {
            primary_min_width: finite_nonnegative(primary_min_width),
            panel_min_width: finite_nonnegative(panel_min_width),
            max_panel_fraction: 0.45,
        }
    }

    pub fn max_panel_fraction(mut self, fraction: f32) -> Self {
        self.max_panel_fraction = finite_nonnegative(fraction).min(1.0);
        self
    }

    /// Resolve widths without owning the caller's visibility state or persistence.
    pub fn resolve(self, available_width: f32, requested_visible: bool) -> PanelMetrics {
        let available = finite_nonnegative(available_width);
        if !requested_visible || self.panel_min_width == 0.0 {
            return collapsed(available);
        }

        let fraction_limit = available * self.max_panel_fraction;
        let inline_panel_width = fraction_limit.min((available - self.primary_min_width).max(0.0));
        if inline_panel_width >= self.panel_min_width {
            return PanelMetrics {
                presentation: PanelPresentation::Inline,
                primary_width: available - inline_panel_width,
                panel_width: inline_panel_width,
            };
        }

        let overlay_panel_width = fraction_limit.min(available);
        if overlay_panel_width >= self.panel_min_width {
            return PanelMetrics {
                presentation: PanelPresentation::Overlay,
                primary_width: available,
                panel_width: overlay_panel_width,
            };
        }

        collapsed(available)
    }
}

fn collapsed(available_width: f32) -> PanelMetrics {
    PanelMetrics {
        presentation: PanelPresentation::Collapsed,
        primary_width: available_width,
        panel_width: 0.0,
    }
}

#[cfg(test)]
#[path = "tests/panel_tests.rs"]
mod tests;
