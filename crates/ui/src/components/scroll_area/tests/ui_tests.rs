use super::*;
use crate::tokens::{SPACE_3XL, SPACE_SM};

struct ScrollFrame {
    inner: egui::Rect,
    outer: egui::Rect,
    offset: f32,
    handle: Option<egui::Rect>,
}

fn scroll_frame(
    ctx: &egui::Context,
    theme: DbProTheme,
    height: f32,
    visible: bool,
    events: Vec<egui::Event>,
) -> ScrollFrame {
    let mut bounds = None;
    let output = crate::test_frame::frame(
        ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 240.0))),
            time: Some(ctx.input(|input| input.time) + 0.25),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let outer = ui.available_rect_before_wrap();
                let scroll = ScrollArea::new(theme)
                    .scrollbars(visible)
                    .id_salt("scrollbar-test")
                    .show_with_output(ui, |ui| {
                        ui.allocate_space(egui::vec2(ui.available_width(), height));
                    });
                bounds = Some((outer, scroll.inner_rect, scroll.state.clamped_offset().y));
            });
        },
    );
    let (outer, inner, offset) = bounds.unwrap();
    fn find_handle(shape: &egui::Shape, inner: egui::Rect) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Rect(rect)
                if rect.rect.left() >= inner.right()
                    && rect.rect.width() <= SPACE_SM
                    && rect.rect.height() >= SPACE_3XL
                    && rect.rect.height() < inner.height() - 1.0
                    && rect.fill != egui::Color32::TRANSPARENT =>
            {
                Some(rect.rect)
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find_handle(shape, inner)),
            _ => None,
        }
    }
    let handle = output.shapes.iter().find_map(|shape| find_handle(&shape.shape, inner));
    ScrollFrame {
        inner,
        outer,
        offset,
        handle,
    }
}

#[test]
fn visible_scrollbars_reserve_a_gutter_only_for_overflow() {
    for theme in [DbProTheme::light(), DbProTheme::dark()] {
        for (height, visible, expected) in [
            (0.0, true, false),
            (50.0, true, false),
            (1000.0, false, false),
            (1000.0, true, true),
        ] {
            let ctx = egui::Context::default();
            theme.apply(&ctx);
            let mut frame = scroll_frame(&ctx, theme, height, visible, vec![]);
            for _ in 0..3 {
                frame = scroll_frame(&ctx, theme, height, visible, vec![]);
            }
            assert_eq!(frame.handle.is_some(), expected, "height={height}, visible={visible}");
            let gutter = frame.outer.width() - frame.inner.width();
            if expected {
                assert!(gutter >= SPACE_SM, "scrollbar must reserve room: {gutter}");
                assert!(frame.outer.contains_rect(frame.handle.unwrap()));
            } else {
                assert!(gutter.abs() < 1.0, "no gutter is needed without a scrollbar: {gutter}");
            }
        }
    }
}

#[test]
fn scrollbar_drag_and_mouse_wheel_both_advance_content() {
    for theme in [DbProTheme::light(), DbProTheme::dark()] {
        let ctx = egui::Context::default();
        theme.apply(&ctx);
        let mut frame = scroll_frame(&ctx, theme, 1000.0, true, vec![]);
        for _ in 0..3 {
            frame = scroll_frame(&ctx, theme, 1000.0, true, vec![]);
        }
        let handle = frame.handle.expect("overflowing content must have a visible handle");
        let point = handle.center();
        scroll_frame(&ctx, theme, 1000.0, true, vec![egui::Event::PointerMoved(point)]);
        scroll_frame(
            &ctx,
            theme,
            1000.0,
            true,
            vec![egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            }],
        );
        let target = point + egui::vec2(0.0, 30.0);
        let dragged = scroll_frame(&ctx, theme, 1000.0, true, vec![egui::Event::PointerMoved(target)]);
        assert!(
            dragged.offset > 0.0,
            "dragging the thumb must advance the scroll offset"
        );
        scroll_frame(
            &ctx,
            theme,
            1000.0,
            true,
            vec![egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );
        let wheeled = scroll_frame(
            &ctx,
            theme,
            1000.0,
            true,
            vec![
                egui::Event::PointerMoved(egui::pos2(80.0, 100.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -60.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Default::default(),
                },
            ],
        );
        assert!(
            wheeled.offset > dragged.offset,
            "wheel input must still scroll after dragging"
        );
    }
}
