use super::*;

#[test]
fn arrow_keys_map_to_cell_movements() {
    assert_eq!(arrow_movement("up"), Some(CellMove::Up));
    assert_eq!(arrow_movement("down"), Some(CellMove::Down));
    assert_eq!(arrow_movement("left"), Some(CellMove::Left));
    assert_eq!(arrow_movement("right"), Some(CellMove::Right));
    assert_eq!(arrow_movement("enter"), None);
}

#[test]
fn primary_modifier_rejects_the_control_and_platform_combination() {
    let both = Modifiers {
        control: true,
        platform: true,
        ..Modifiers::default()
    };
    assert!(!has_primary_modifier(&both));
    assert!(!has_primary_modifier(&Modifiers::default()));
}
