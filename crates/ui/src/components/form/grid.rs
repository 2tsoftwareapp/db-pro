use egui::Ui;

use crate::{components::ResponsiveGrid, tokens::FORM_FIELD_GAP};

/// Two-column field layout that collapses to one column when local width is insufficient.
#[derive(Clone, Copy, Debug)]
pub struct FormGrid {
    min_field_width: f32,
    gap: f32,
}

impl FormGrid {
    pub fn new(min_field_width: f32) -> Self {
        Self {
            min_field_width,
            gap: FORM_FIELD_GAP,
        }
    }

    pub fn gap(mut self, points: f32) -> Self {
        self.gap = points;
        self
    }

    /// Render fields in input order, bounded to at most two locally sized columns.
    pub fn show<T, I, R>(self, ui: &mut Ui, fields: I, add_field: impl FnMut(&mut Ui, T) -> R) -> Vec<R>
    where
        I: IntoIterator<Item = T>,
    {
        ResponsiveGrid::new(self.min_field_width)
            .gap(self.gap)
            .max_columns(2)
            .show(ui, fields, add_field)
    }
}

#[cfg(test)]
#[path = "tests/grid_tests.rs"]
mod tests;
