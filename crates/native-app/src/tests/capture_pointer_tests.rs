use super::{apply_capture_pointer, parse_capture_pointer};
use eframe::egui::{CentralPanel, Context, Event, PointerButton, Pos2, RawInput, Rect, Sense};

#[test]
fn capture_pointer_parses_coordinates_and_pressed_state() {
    assert_eq!(
        parse_capture_pointer(Some("1240,255"), true),
        Some((Pos2::new(1240.0, 255.0), true))
    );
    assert_eq!(
        parse_capture_pointer(Some(" 12.5, 34.5 "), false),
        Some((Pos2::new(12.5, 34.5), false))
    );
}

#[test]
fn capture_pointer_rejects_malformed_or_non_finite_coordinates() {
    for value in [
        None,
        Some(""),
        Some("12"),
        Some("12,"),
        Some(",34"),
        Some("a,34"),
        Some("NaN,34"),
        Some("12,inf"),
        Some("-1,34"),
    ] {
        assert_eq!(parse_capture_pointer(value, false), None, "value: {value:?}");
    }
}

#[test]
fn capture_pointer_hover_emits_only_pointer_movement() {
    let mut input = RawInput::default();
    apply_capture_pointer(&mut input, Pos2::new(1240.0, 255.0), false);

    assert_eq!(input.events, vec![Event::PointerMoved(Pos2::new(1240.0, 255.0))]);
}

#[test]
fn capture_pointer_changes_real_widget_hover_and_press_state() {
    let ctx = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, Pos2::new(300.0, 200.0).to_vec2());
    let button_size = Pos2::new(40.0, 40.0).to_vec2();
    let mut button_center = Pos2::ZERO;
    let mut initial = ctx.run_ui(
        RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            CentralPanel::default().show(ui, |ui| {
                let (_, response) = ui.allocate_exact_size(button_size, Sense::click());
                button_center = response.rect.center();
            });
        },
    );
    initial.textures_delta.clear();

    for pressed in [false, true] {
        let mut input = RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        apply_capture_pointer(&mut input, button_center, pressed);
        let mut hovered = false;
        let mut active = false;
        let mut response_rect = Rect::NOTHING;
        let mut output = ctx.run_ui(input, |ui| {
            CentralPanel::default().show(ui, |ui| {
                let (_, response) = ui.allocate_exact_size(button_size, Sense::click());
                response_rect = response.rect;
                hovered = response.hovered();
                active = response.is_pointer_button_down_on();
            });
        });
        output.textures_delta.clear();
        assert_eq!(ctx.input(|input| input.pointer.latest_pos()), Some(button_center));
        assert!(hovered, "pointer {button_center:?} must hover widget {response_rect:?}");
        assert_eq!(active, pressed, "pressed={pressed}");
    }
}

#[test]
fn capture_pointer_active_emits_movement_and_primary_press() {
    let mut input = RawInput::default();
    apply_capture_pointer(&mut input, Pos2::new(1240.0, 255.0), true);

    assert_eq!(input.events.len(), 2);
    assert_eq!(input.events[0], Event::PointerMoved(Pos2::new(1240.0, 255.0)));
    assert!(matches!(
        input.events[1],
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            ..
        } if pos == Pos2::new(1240.0, 255.0)
    ));
}
