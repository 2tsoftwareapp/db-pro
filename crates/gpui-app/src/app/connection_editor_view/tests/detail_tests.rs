use super::*;

#[test]
fn plain_enter_saves_only_a_focused_form_field_and_fills_a_uri() {
    let key = Enter {
        secondary: false,
        shift: false,
    };
    assert_eq!(enter_action(&key, false, true), EnterAction::Save);
    assert_eq!(enter_action(&key, true, false), EnterAction::FillFields);
    assert_eq!(enter_action(&key, false, false), EnterAction::Propagate);
}

#[test]
fn modified_enter_keeps_the_inputs_own_behavior() {
    for (secondary, shift) in [(true, false), (false, true)] {
        let key = Enter { secondary, shift };
        assert_eq!(enter_action(&key, false, true), EnterAction::Propagate);
        assert_eq!(enter_action(&key, true, false), EnterAction::Propagate);
    }
}
