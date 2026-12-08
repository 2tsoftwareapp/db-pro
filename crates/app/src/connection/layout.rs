/// Render one logical form row with local-width cells that collapse to one
/// column when the connection dialog cannot fit two 240-point fields.
#[allow(clippy::type_complexity)]
pub fn responsive_form_row(ui: &mut egui::Ui, cells: Vec<Box<dyn FnOnce(&mut egui::Ui, f32) + '_>>) {
    crate::components::FormGrid::new(240.0)
        .gap(crate::tokens::SPACE_SM)
        .show(ui, cells, |ui, draw_cell| draw_cell(ui, ui.available_width()));
}

/// Widths for the SQLite database-file row (input + trailing Browse button).
pub fn sqlite_file_row(available_width: f32, gap: f32) -> (f32, f32) {
    let button_w = 110.0;
    let input_w = (available_width - button_w - gap).max(0.0);
    (input_w, button_w)
}

#[cfg(test)]
#[path = "tests/layout_tests.rs"]
mod tests;
