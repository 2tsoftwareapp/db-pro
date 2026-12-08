use crate::{components::form::FormGrid, test_frame};
use egui::{CentralPanel, RawInput, Sense, Vec2};

#[test]
fn form_grid_uses_one_column_when_two_minimum_fields_do_not_fit() {
    let rects = grid_rects(400.0, 220.0, 2);
    assert_eq!(rects.len(), 2);
    assert!(rects[1].top() > rects[0].top());
}

#[test]
fn form_grid_uses_two_columns_when_minimum_fields_fit() {
    let rects = grid_rects(600.0, 220.0, 2);
    assert_eq!(rects.len(), 2);
    assert_eq!(rects[0].top(), rects[1].top());
    assert!(rects[0].left() < rects[1].left());
}

#[test]
fn form_grid_bounds_partial_last_row() {
    let context = egui::Context::default();
    let mut rects = Vec::new();
    let _ = test_frame::frame(&context, RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(600.0, 200.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    FormGrid::new(220.0).show(ui, 0..3, |cell, _| {
                        let (rect, _) =
                            cell.allocate_exact_size(Vec2::new(cell.available_width(), 10.0), Sense::hover());
                        rects.push(rect);
                    });
                },
            );
        });
    });

    assert_eq!(rects.len(), 3);
    assert!(rects.iter().all(|rect| rect.width() <= 600.0));
    assert!(rects[2].top() > rects[1].top());
}

#[test]
fn form_grid_normalizes_invalid_widths() {
    let context = egui::Context::default();
    let mut count = 0;
    let _ = test_frame::frame(&context, RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(200.0, 200.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    FormGrid::new(f32::NAN).gap(f32::INFINITY).show(ui, 0..3, |cell, _| {
                        count += 1;
                        assert!(cell.available_width().is_finite());
                        assert!(cell.available_width() >= 0.0);
                    });
                },
            );
        });
    });

    assert_eq!(count, 3);
}

fn grid_rects(width: f32, min_field_width: f32, count: usize) -> Vec<egui::Rect> {
    let context = egui::Context::default();
    let mut rects = Vec::new();
    let _ = test_frame::frame(&context, RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(width, 200.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    FormGrid::new(min_field_width).show(ui, 0..count, |cell, _| {
                        let (rect, _) =
                            cell.allocate_exact_size(Vec2::new(cell.available_width(), 10.0), Sense::hover());
                        rects.push(rect);
                    });
                },
            );
        });
    });
    rects
}
