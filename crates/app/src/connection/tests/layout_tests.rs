use super::*;
use egui::{CentralPanel, Layout, Pos2, RawInput, Rect, Sense, Vec2};
use std::cell::RefCell;

fn field_row_rects(parent_width: f32, cell_count: usize) -> (Rect, Vec<Rect>) {
    let ctx = egui::Context::default();
    let row_rects = RefCell::new(Vec::new());
    let mut parent_rect = Rect::NOTHING;
    crate::test_frame::frame(
        &ctx,
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 500.0))),
            ..Default::default()
        },
        |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(parent_width, 400.0),
                    Layout::top_down(egui::Align::Min),
                    |ui| {
                        parent_rect = ui.max_rect();
                        responsive_form_row(
                            ui,
                            (0..cell_count)
                                .map(|_| {
                                    Box::new(|ui: &mut egui::Ui, width| {
                                        row_rects
                                            .borrow_mut()
                                            .push(ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover()).0);
                                    }) as Box<dyn FnOnce(&mut egui::Ui, f32)>
                                })
                                .collect(),
                        );
                    },
                );
            });
        },
    );
    (parent_rect, row_rects.into_inner())
}

#[test]
fn responsive_form_row_stacks_inside_a_compact_parent() {
    let (parent, cells) = field_row_rects(420.0, 4);

    assert_eq!(cells.len(), 4);
    assert!(cells.windows(2).all(|pair| pair[0].min.y < pair[1].min.y));
    assert!(cells.iter().all(|cell| cell.max.x <= parent.max.x));
}

#[test]
fn responsive_form_row_keeps_two_columns_when_they_fit() {
    let (parent, cells) = field_row_rects(700.0, 2);

    assert_eq!(cells.len(), 2);
    assert_eq!(cells[0].min.y, cells[1].min.y);
    assert!(cells.iter().all(|cell| cell.max.x <= parent.max.x));
}

#[test]
fn sqlite_file_row_fits_at_the_inline_width_tier_boundary() {
    let (input_width, button_width) = sqlite_file_row(520.0, crate::tokens::SPACE_SM);

    assert!(input_width + button_width + crate::tokens::SPACE_SM <= 520.0);
}
