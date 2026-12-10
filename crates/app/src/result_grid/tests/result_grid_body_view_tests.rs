//! Tests for `../result_grid_body_view.rs`.
//!
//! #574: the body used a vertical scroll area nested inside a horizontal one, so
//! the vertical scrollbar sat at the right edge of the *content* — off-screen for
//! a wide table. The body is now a single two-axis area whose rows are virtualized
//! by these two helpers, the same window `show_rows` used to compute.

use super::*;

const ROW_HEIGHT: f32 = 28.0;

#[test]
fn first_visible_row_tracks_the_vertical_offset() {
    assert_eq!(grid_first_visible_row(0.0, ROW_HEIGHT, 10_000), 0);
    assert_eq!(grid_first_visible_row(27.9, ROW_HEIGHT, 10_000), 0);
    assert_eq!(grid_first_visible_row(28.0, ROW_HEIGHT, 10_000), 1);
    assert_eq!(grid_first_visible_row(280.0, ROW_HEIGHT, 10_000), 10);
    // Scrolling past the end clamps instead of overflowing.
    assert_eq!(grid_first_visible_row(1_000_000.0, ROW_HEIGHT, 100), 100);
}

#[test]
fn visible_window_covers_offscreen_rows_and_stops_after_the_last() {
    // A viewport 10 rows tall starting at row 10 must include row 20 partially.
    let first = grid_first_visible_row(280.0, ROW_HEIGHT, 10_000);
    let last = grid_last_visible_row(280.0 + 10.0 * ROW_HEIGHT, ROW_HEIGHT, 10_000);
    assert_eq!(first, 10);
    assert_eq!(last, 21);
    // A bottom offset past the end still stops at the last row.
    assert_eq!(grid_last_visible_row(1_000.0, ROW_HEIGHT, 3), 3);
}

#[test]
fn degenerate_row_height_never_divides_by_zero() {
    assert_eq!(grid_first_visible_row(100.0, 0.0, 50), 0);
    assert_eq!(grid_last_visible_row(100.0, 0.0, 50), 50);
}

#[derive(Default)]
struct RowPlacement {
    header: Option<egui::Rect>,
    first_row: Option<egui::Rect>,
    row_clip: Option<egui::Rect>,
}

impl ResultGridBodyRenderer for RowPlacement {
    fn draw_header(&mut self, ui: &mut egui::Ui, _: &UiQueryResult, _: &[usize], widths: &[f32], _: &[usize]) {
        self.header = Some(ui.allocate_exact_size(
            egui::vec2(GRID_ROW_NUMBER_WIDTH + widths.iter().sum::<f32>(), GRID_HEADER_HEIGHT),
            egui::Sense::hover(),
        ).0);
    }

    fn draw_row(&mut self, ui: &mut egui::Ui, input: ResultGridRowInput<'_>) {
        let rect = ui.allocate_exact_size(egui::vec2(100.0, GRID_ROW_HEIGHT), egui::Sense::hover()).0;
        if input.position == 0 {
            self.first_row = Some(rect);
            self.row_clip = Some(ui.clip_rect());
        }
    }
}

#[test]
fn data_rows_start_directly_below_the_header_and_inside_the_viewport() {
    let result = UiQueryResult {
        columns: vec![crate::UiColumn { name: "id".into(), data_type: "NUMBER".into(), nullable: false }],
        rows: (0..15).map(|i| vec![crate::UiCell::Number(i.to_string())]).collect(),
        row_count: 15,
        duration_ms: 0,
    };
    let indexes: Vec<_> = (0..15).collect();
    let order = [0];
    let selection = GridSelectionLookup::new(&indexes, &order);
    for theme in [DbProTheme::light(), DbProTheme::dark()] {
        for (width, height) in [(1280.0, 800.0), (1440.0, 900.0), (1920.0, 1080.0)] {
            for column_width in [100.0, 8000.0] {
                let ctx = egui::Context::default();
                let mut placement = RowPlacement::default();
                for _ in 0..3 {
                    crate::test_frame::frame(&ctx, egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))),
                        ..Default::default()
                    }, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            draw_body(ui, ResultGridBodyContext {
                                result: &result, indexes: &indexes, widths: &[column_width], order: &order,
                                editable: false, row_offset: 0, selection_lookup: &selection, theme,
                            }, &mut placement);
                        });
                    });
                }
                let header = placement.header.expect("header should render");
                let row = placement.first_row.expect("first data row should render");
                assert!((row.top() - header.bottom()).abs() < 2.0,
                    "first data row {row:?} must follow header {header:?} at {width}x{height}");
                assert!(placement.row_clip.unwrap().contains_rect(row), "first data row must be visible");
            }
        }
    }
}
