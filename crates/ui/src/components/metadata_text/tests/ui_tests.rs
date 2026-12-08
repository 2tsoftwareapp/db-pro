use crate::{components::MetadataText, DbProTheme};
use egui::{CentralPanel, Context, Pos2, RawInput, Rect, Vec2};

#[test]
fn metadata_text_preserves_full_string_in_tooltip_when_truncated() {
    let source = "customers_東京_database_with_a_long_schema_name";
    let context = Context::default();
    let theme = DbProTheme::light();
    DbProTheme::install_fonts(&context);
    theme.apply(&context);
    let draw = |ctx: &Context, input| {
        let mut bounds = None;
        let output = crate::test_frame::frame(ctx, input, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(500.0, 120.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        bounds = Some(MetadataText::new(source, theme).max_width(80.0).show(ui).rect);
                    },
                );
            });
        });
        (output, bounds.expect("metadata response bounds"))
    };

    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
    let (_, target_bounds) = draw(
        &context,
        RawInput {
            screen_rect: Some(screen),
            time: Some(0.0),
            ..Default::default()
        },
    );
    let target = target_bounds.center();

    let mut output = None;
    for time in [0.2, 0.4, 0.6] {
        output = Some(draw(
            &context,
            RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                events: vec![egui::Event::PointerMoved(target)],
                ..Default::default()
            },
        ));
    }

    let painted: Vec<_> = output
        .unwrap()
        .0
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_string()),
            _ => None,
        })
        .collect();
    assert!(painted.iter().any(|text| text == source));
}

#[test]
fn metadata_text_keeps_short_strings_unchanged() {
    let (painted, _) = render_text("users", 120.0);
    assert!(painted.iter().any(|text| text == "users"));
}

#[test]
fn metadata_text_truncates_unicode_without_splitting() {
    let (painted, _) = render_text("表名 customers_orders", 70.0);
    let label = painted.first().expect("metadata label");
    assert!(label.ends_with('…'));
    assert!(label.is_char_boundary(label.len()));
}

#[test]
fn metadata_text_respects_max_width() {
    let (_, bounds) = render_text("customers_orders_with_a_long_name", 72.0);
    assert!(bounds.width() <= 72.0);
}

#[test]
fn metadata_text_does_not_reserve_max_width_for_short_value() {
    let (_, bounds) = render_text("users", 200.0);
    assert!(bounds.width() < 200.0);
}

fn render_text(source: &str, max_width: f32) -> (Vec<String>, Rect) {
    let context = Context::default();
    let theme = DbProTheme::light();
    DbProTheme::install_fonts(&context);
    theme.apply(&context);
    let mut bounds = None;
    let output = crate::test_frame::frame(&context, RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(500.0, 120.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    bounds = Some(MetadataText::new(source, theme).max_width(max_width).show(ui).rect);
                },
            );
        });
    });
    let painted = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_string()),
            _ => None,
        })
        .collect();
    (painted, bounds.expect("metadata response bounds"))
}
