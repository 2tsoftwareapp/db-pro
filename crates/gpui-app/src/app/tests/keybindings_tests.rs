use super::*;

#[test]
fn catalog_has_all_38_commands() {
    let catalog = default_keybinding_catalog();
    assert_eq!(catalog.len(), 38);
    assert_eq!(find_command("view.toggle_sidebar").unwrap().default_shortcut, "mod+b");
    assert_eq!(find_command("view.toggle_services").unwrap().default_shortcut, "mod+8");
    assert_eq!(find_command("view.zoom_in").unwrap().default_shortcut, "mod+=");
    assert_eq!(find_command("view.zoom_out").unwrap().default_shortcut, "mod+-");
    assert_eq!(find_command("view.zoom_reset").unwrap().default_shortcut, "mod+0");
    assert_eq!(find_command("editor.comment").unwrap().default_shortcut, "mod+/");
    assert_eq!(
        find_command("editor.block_comment").unwrap().default_shortcut,
        "mod+shift+/"
    );
    assert_eq!(find_command("editor.duplicate").unwrap().default_shortcut, "mod+d");
    assert_eq!(
        find_command("editor.duplicate_alt").unwrap().default_shortcut,
        "mod+alt+down"
    );
    assert_eq!(find_command("editor.move_line_up").unwrap().default_shortcut, "alt+up");
    assert_eq!(
        find_command("editor.move_line_down").unwrap().default_shortcut,
        "alt+down"
    );
    assert_eq!(find_command("editor.go_to_line").unwrap().default_shortcut, "mod+l");
    assert_eq!(
        find_command("editor.uppercase").unwrap().default_shortcut,
        "mod+shift+x"
    );
    assert_eq!(
        find_command("editor.lowercase").unwrap().default_shortcut,
        "mod+shift+y"
    );
    assert_eq!(find_command("settings.open").unwrap().default_shortcut, "mod+,");
    assert_eq!(find_command("query.close").unwrap().default_shortcut, "mod+w");
    assert_eq!(find_command("section.query").unwrap().default_shortcut, "mod+1");
    assert_eq!(
        find_command("palette.commands").unwrap().default_shortcut,
        "mod+shift+p"
    );
    assert_eq!(
        find_command("query.run_all").unwrap().default_shortcut,
        "mod+shift+enter"
    );
}

#[test]
fn chord_parser_and_formatting_work_across_platforms() {
    let chord = parse_chord("Ctrl+Shift+P").expect("valid chord");
    assert_eq!(chord.canonical_string(), "mod+shift+p");
    assert_eq!(format_chord_label("mod+shift+p", true), "⇧⌘P");
    assert_eq!(format_chord_label("mod+shift+p", false), "Ctrl+Shift+P");
    assert_eq!(format_chord_label("mod+/", true), "⌘/");
    assert_eq!(format_chord_label("f5", true), "F5");
    assert!(parse_chord("plainkey").is_none());
    assert!(parse_chord("").is_none());
}

#[test]
fn conflict_detection_catches_aliases() {
    let mut overrides = BTreeMap::new();
    save_override(&mut overrides, "palette.quick_open", "ctrl+k").expect("save");
    let conflicts = find_conflicts(&overrides);
    assert!(
        conflicts.iter().any(|(chord, ids)| chord == "mod+k"
            && ids.contains(&"palette.quick_open".to_owned())
            && ids.contains(&"palette.quick_open_alt".to_owned())),
        "expected conflict for mod+k, got {conflicts:?}"
    );
    let ids = conflict_command_ids(&overrides);
    assert!(ids.contains("palette.quick_open"));
    assert!(ids.contains("palette.quick_open_alt"));
    assert!(reset_one(&mut overrides, "palette.quick_open"));
    assert!(find_conflicts(&overrides).is_empty());
}

#[test]
fn keystroke_matcher_distinguishes_shift_and_platform() {
    let overrides = BTreeMap::new();
    let mod_p = Keystroke {
        modifiers: Modifiers {
            platform: true,
            ..Modifiers::default()
        },
        key: "p".to_owned(),
        key_char: None,
    };
    let mod_shift_p = Keystroke {
        modifiers: Modifiers {
            platform: true,
            shift: true,
            ..Modifiers::default()
        },
        key: "p".to_owned(),
        key_char: None,
    };
    assert_eq!(
        match_keystroke_command(&mod_p, &overrides, true),
        Some("palette.quick_open")
    );
    assert_eq!(
        match_keystroke_command(&mod_shift_p, &overrides, true),
        Some("palette.commands")
    );
    let f5 = Keystroke {
        modifiers: Modifiers::default(),
        key: "f5".to_owned(),
        key_char: None,
    };
    assert_eq!(match_keystroke_command(&f5, &overrides, true), Some("query.run"));
}

#[test]
fn save_override_reverts_when_matching_default() {
    let mut overrides = BTreeMap::new();
    save_override(&mut overrides, "query.save", "mod+alt+s").unwrap();
    assert_eq!(overrides.get("query.save").map(String::as_str), Some("mod+alt+s"));
    save_override(&mut overrides, "query.save", "ctrl+s").unwrap();
    assert!(!overrides.contains_key("query.save"));
}

#[test]
fn f5_can_be_rebound_via_user_override() {
    let mut overrides = BTreeMap::new();
    save_override(&mut overrides, "query.run_all", "f5").unwrap();
    let f5 = Keystroke {
        modifiers: Modifiers::default(),
        key: "f5".to_owned(),
        key_char: None,
    };
    assert_eq!(match_keystroke_command(&f5, &overrides, true), Some("query.run_all"));
}

#[test]
fn zoom_shortcuts_match_equals_plus_minus_and_zero() {
    let overrides = BTreeMap::new();
    let cmd_eq = Keystroke {
        modifiers: Modifiers {
            platform: true,
            ..Modifiers::default()
        },
        key: "=".to_owned(),
        key_char: Some("=".to_owned()),
    };
    let cmd_shift_eq = Keystroke {
        modifiers: Modifiers {
            platform: true,
            shift: true,
            ..Modifiers::default()
        },
        key: "=".to_owned(),
        key_char: Some("+".to_owned()),
    };
    let cmd_plus = Keystroke {
        modifiers: Modifiers {
            platform: true,
            ..Modifiers::default()
        },
        key: "+".to_owned(),
        key_char: Some("+".to_owned()),
    };
    let cmd_minus = Keystroke {
        modifiers: Modifiers {
            platform: true,
            ..Modifiers::default()
        },
        key: "-".to_owned(),
        key_char: Some("-".to_owned()),
    };
    let cmd_zero = Keystroke {
        modifiers: Modifiers {
            platform: true,
            ..Modifiers::default()
        },
        key: "0".to_owned(),
        key_char: Some("0".to_owned()),
    };
    let ctrl_eq = Keystroke {
        modifiers: Modifiers {
            control: true,
            ..Modifiers::default()
        },
        key: "=".to_owned(),
        key_char: Some("=".to_owned()),
    };

    assert_eq!(match_keystroke_command(&cmd_eq, &overrides, true), Some("view.zoom_in"));
    assert_eq!(
        match_keystroke_command(&cmd_shift_eq, &overrides, true),
        Some("view.zoom_in")
    );
    assert_eq!(
        match_keystroke_command(&cmd_plus, &overrides, true),
        Some("view.zoom_in")
    );
    assert_eq!(
        match_keystroke_command(&cmd_minus, &overrides, true),
        Some("view.zoom_out")
    );
    assert_eq!(
        match_keystroke_command(&cmd_zero, &overrides, true),
        Some("view.zoom_reset")
    );
    assert_eq!(
        match_keystroke_command(&ctrl_eq, &overrides, false),
        Some("view.zoom_in")
    );
    assert_eq!(parse_chord("cmd++").unwrap().canonical_string(), "mod+=");
    assert_eq!(parse_chord("mod+plus").unwrap().canonical_string(), "mod+=");
    assert_eq!(parse_chord("mod+minus").unwrap().canonical_string(), "mod+-");
}

#[test]
fn keystroke_recorder_and_conflict_peers_work() {
    let mod_shift_f = Keystroke {
        modifiers: Modifiers {
            platform: true,
            shift: true,
            ..Modifiers::default()
        },
        key: "f".to_owned(),
        key_char: None,
    };
    let recorded = keystroke_to_chord(&mod_shift_f, true).expect("recorded chord");
    assert_eq!(recorded.canonical_string(), "mod+shift+f");

    let plain_a = Keystroke {
        modifiers: Modifiers::default(),
        key: "a".to_owned(),
        key_char: Some("a".to_owned()),
    };
    assert!(keystroke_to_chord(&plain_a, true).is_none());

    let mut overrides = BTreeMap::new();
    save_override(&mut overrides, "settings.open", "mod+k").unwrap();
    let peers = conflict_peer_titles(&overrides, "settings.open");
    assert_eq!(peers, vec!["Quick Open (alternate)"]);
}

fn control_keystroke(key: &str, key_char: Option<&str>, shift: bool) -> Keystroke {
    Keystroke {
        modifiers: Modifiers {
            control: true,
            shift,
            ..Modifiers::default()
        },
        key: key.to_owned(),
        key_char: key_char.map(str::to_owned),
    }
}

#[test]
fn chord_requires_exactly_its_modifiers() {
    let copy = parse_chord("mod+c").unwrap();
    assert!(copy.matches_keystroke(&control_keystroke("c", None, false), false));
    assert!(!copy.matches_keystroke(&control_keystroke("c", None, true), false));
    assert!(!copy.matches_keystroke(&control_keystroke("c", None, false), true));
}

#[test]
fn zoom_in_accepts_plus_with_or_without_shift() {
    let zoom_in = parse_chord("mod+=").unwrap();
    assert!(zoom_in.matches_keystroke(&control_keystroke("=", None, false), false));
    assert!(zoom_in.matches_keystroke(&control_keystroke("=", Some("+"), true), false));
    assert!(!zoom_in.matches_keystroke(&control_keystroke("-", None, false), false));
}
