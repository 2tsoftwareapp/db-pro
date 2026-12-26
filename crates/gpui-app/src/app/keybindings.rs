//! Rebindable command catalog, chord parser, conflict detection, and shell dispatcher.

use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::{Keystroke, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeybindingCommand {
    pub(crate) id: &'static str,
    pub(crate) title: &'static str,
    pub(crate) default_shortcut: &'static str,
    pub(crate) workspace_only: bool,
}

/// 38-command keybinding catalog covering navigation, zoom, query workbench, tabs, settings, and sections.
const CATALOG: [KeybindingCommand; 38] = [
    KeybindingCommand {
        id: "palette.quick_open",
        title: "Quick Open",
        default_shortcut: "mod+p",
        workspace_only: false,
    },
    KeybindingCommand {
        id: "palette.commands",
        title: "Command Palette",
        default_shortcut: "mod+shift+p",
        workspace_only: false,
    },
    KeybindingCommand {
        id: "palette.quick_open_alt",
        title: "Quick Open (alternate)",
        default_shortcut: "mod+k",
        workspace_only: false,
    },
    KeybindingCommand {
        id: "settings.open",
        title: "Open Settings",
        default_shortcut: "mod+,",
        workspace_only: false,
    },
    KeybindingCommand {
        id: "view.toggle_sidebar",
        title: "Toggle Sidebar",
        default_shortcut: "mod+b",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "view.toggle_services",
        title: "Toggle Services",
        default_shortcut: "mod+8",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "view.zoom_in",
        title: "Zoom In",
        default_shortcut: "mod+=",
        workspace_only: false,
    },
    KeybindingCommand {
        id: "view.zoom_out",
        title: "Zoom Out",
        default_shortcut: "mod+-",
        workspace_only: false,
    },
    KeybindingCommand {
        id: "view.zoom_reset",
        title: "Reset Zoom",
        default_shortcut: "mod+0",
        workspace_only: false,
    },
    KeybindingCommand {
        id: "editor.find",
        title: "Find in Editor",
        default_shortcut: "mod+f",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "query.save",
        title: "Save Query",
        default_shortcut: "mod+s",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "query.save_as",
        title: "Save Query As",
        default_shortcut: "mod+shift+s",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "query.run",
        title: "Run Query",
        default_shortcut: "mod+enter",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "query.run_all",
        title: "Run Script",
        default_shortcut: "mod+shift+enter",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "query.format",
        title: "Format Query",
        default_shortcut: "mod+shift+f",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "connection.new",
        title: "New Connection",
        default_shortcut: "mod+n",
        workspace_only: false,
    },
    KeybindingCommand {
        id: "query.new",
        title: "New Query",
        default_shortcut: "mod+t",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "query.close",
        title: "Close Query Tab",
        default_shortcut: "mod+w",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "query.reopen",
        title: "Reopen Closed Tab",
        default_shortcut: "mod+shift+t",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "table.open",
        title: "Open Table",
        default_shortcut: "mod+o",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "result.focus",
        title: "Focus Results",
        default_shortcut: "mod+shift+r",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "editor.comment",
        title: "Toggle Comment",
        default_shortcut: "mod+/",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "editor.block_comment",
        title: "Toggle Block Comment",
        default_shortcut: "mod+shift+/",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "editor.duplicate",
        title: "Duplicate Line or Selection",
        default_shortcut: "mod+d",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "editor.duplicate_alt",
        title: "Duplicate Line or Selection (alternate)",
        default_shortcut: "mod+alt+down",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "editor.move_line_up",
        title: "Move Line Up",
        default_shortcut: "alt+up",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "editor.move_line_down",
        title: "Move Line Down",
        default_shortcut: "alt+down",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "editor.go_to_line",
        title: "Go to Line",
        default_shortcut: "mod+l",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "editor.uppercase",
        title: "Uppercase Selection",
        default_shortcut: "mod+shift+x",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "editor.lowercase",
        title: "Lowercase Selection",
        default_shortcut: "mod+shift+y",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "section.query",
        title: "Go to Query",
        default_shortcut: "mod+1",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "section.builder",
        title: "Go to Query Builder",
        default_shortcut: "mod+2",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "section.compare",
        title: "Go to Schema Compare",
        default_shortcut: "mod+3",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "section.data",
        title: "Go to Data Tools",
        default_shortcut: "mod+4",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "section.files",
        title: "Go to Workspace Files",
        default_shortcut: "mod+5",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "section.agent",
        title: "Go to AI Agent",
        default_shortcut: "mod+6",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "section.tasks",
        title: "Go to Saved Tasks",
        default_shortcut: "mod+7",
        workspace_only: true,
    },
    KeybindingCommand {
        id: "section.snapshots",
        title: "Go to Snapshot Compare",
        default_shortcut: "mod+9",
        workspace_only: true,
    },
];

/// Intents targeting `QueryWorkbench` features wired by Wave 4B without editing `query_workbench*` in Wave 3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WorkbenchIntent {
    #[allow(dead_code)] // Matched by `QueryWorkbench::apply_workbench_intent`.
    ToggleSidebar,
    FindInEditor,
    SaveQueryAs,
    FocusResults,
    ToggleComment,
    ToggleBlockComment,
    Duplicate,
    MoveLineUp,
    MoveLineDown,
    GoToLine,
    Uppercase,
    Lowercase,
    OpenTable {
        schema: Option<String>,
        name: Option<String>,
    },
    OpenColumn {
        schema: String,
        table: String,
        column: String,
    },
    OpenWorkspaceFile(String),
}

impl WorkbenchIntent {
    /// Whether the intent acts on the query tab in front, rather than opening something else.
    pub(crate) fn needs_query_tab(&self) -> bool {
        match self {
            Self::FindInEditor
            | Self::SaveQueryAs
            | Self::FocusResults
            | Self::ToggleComment
            | Self::ToggleBlockComment
            | Self::Duplicate
            | Self::MoveLineUp
            | Self::MoveLineDown
            | Self::GoToLine
            | Self::Uppercase
            | Self::Lowercase => true,
            Self::ToggleSidebar | Self::OpenTable { .. } | Self::OpenColumn { .. } | Self::OpenWorkspaceFile(_) => {
                false
            }
        }
    }
}

pub(crate) fn default_keybinding_catalog() -> &'static [KeybindingCommand] {
    &CATALOG
}

pub(crate) fn find_command(command_id: &str) -> Option<KeybindingCommand> {
    CATALOG.iter().copied().find(|cmd| cmd.id == command_id)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ShortcutChord {
    pub(crate) key: String,
    pub(crate) want_mod: bool,
    pub(crate) want_shift: bool,
    pub(crate) want_alt: bool,
}

impl ShortcutChord {
    pub(crate) fn canonical_string(&self) -> String {
        let mut parts = Vec::new();
        if self.want_mod {
            parts.push("mod");
        }
        if self.want_alt {
            parts.push("alt");
        }
        if self.want_shift {
            parts.push("shift");
        }
        parts.push(&self.key);
        parts.join("+")
    }

    pub(crate) fn matches_keystroke(&self, keystroke: &Keystroke, is_macos: bool) -> bool {
        let modifiers = &keystroke.modifiers;
        let (primary, secondary) = if is_macos {
            (modifiers.platform, modifiers.control)
        } else {
            (modifiers.control, modifiers.platform)
        };
        if self.want_mod != (primary && !secondary) || self.want_alt != modifiers.alt {
            return false;
        }
        let pressed = keystroke.key.trim().to_ascii_lowercase();
        let typed = keystroke.key_char.as_deref();
        if self.is_zoom_in() && (matches!(pressed.as_str(), "=" | "+") || typed == Some("+")) {
            return true;
        }
        self.want_shift == modifiers.shift && (pressed == self.key || (self.key == "/" && typed == Some("/")))
    }

    /// "+" needs Shift on most layouts, so this chord matches with or without Shift.
    fn is_zoom_in(&self) -> bool {
        self.key == "=" && self.want_mod && !self.want_shift && !self.want_alt
    }

    pub(crate) fn to_keystroke(&self, is_macos: bool) -> Keystroke {
        Keystroke {
            modifiers: Modifiers {
                platform: is_macos && self.want_mod,
                control: !is_macos && self.want_mod,
                shift: self.want_shift,
                alt: self.want_alt,
                function: false,
            },
            key: self.key.clone(),
            key_char: None,
        }
    }
}

pub(crate) fn parse_chord(token: &str) -> Option<ShortcutChord> {
    let trimmed = token.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    let normalized_token = if let Some(prefix) = trimmed.strip_suffix("++") {
        format!("{prefix}+=")
    } else {
        trimmed
    };
    let mut want_mod = false;
    let mut want_shift = false;
    let mut want_alt = false;
    let mut key_part: Option<&str> = None;

    for raw in normalized_token.split('+').map(str::trim) {
        match raw {
            "" => return None,
            "mod" | "cmd" | "command" | "ctrl" | "control" => want_mod = true,
            "shift" => want_shift = true,
            "alt" | "option" | "opt" => want_alt = true,
            other => {
                if key_part.is_some() {
                    return None;
                }
                key_part = Some(other);
            }
        }
    }

    let key = normalize_key_name(key_part?)?;
    if !want_mod && !want_alt && !want_shift && !is_function_key(&key) {
        // Require at least one modifier for non-function keys so plain typing is never hijacked.
        return None;
    }
    Some(ShortcutChord {
        key,
        want_mod,
        want_shift,
        want_alt,
    })
}

fn is_function_key(key: &str) -> bool {
    matches!(
        key,
        "f1" | "f2" | "f3" | "f4" | "f5" | "f6" | "f7" | "f8" | "f9" | "f10" | "f11" | "f12"
    )
}

fn normalize_key_name(raw: &str) -> Option<String> {
    let normalized = match raw {
        "/" | "slash" => "/",
        "=" | "+" | "plus" | "equal" => "=",
        "-" | "minus" => "-",
        "enter" | "return" => "enter",
        "escape" | "esc" => "escape",
        "delete" | "del" => "delete",
        "backspace" | "space" | "tab" | "up" | "down" | "left" | "right" => raw,
        "," | "." | "[" | "]" | ";" | "'" | "\\" => raw,
        other if is_function_key(other) => other,
        other if other.len() == 1 && other.chars().all(|ch| ch.is_ascii_alphanumeric()) => other,
        _ => return None,
    };
    Some(normalized.to_owned())
}

pub(crate) fn format_chord_label(token: &str, is_macos: bool) -> String {
    let Some(chord) = parse_chord(token) else {
        return token.to_owned();
    };
    let key_display = format_key_display(&chord.key, is_macos);
    if is_macos {
        let mut out = String::new();
        if chord.want_alt {
            out.push('⌥');
        }
        if chord.want_shift {
            out.push('⇧');
        }
        if chord.want_mod {
            out.push('⌘');
        }
        out.push_str(&key_display);
        out
    } else {
        let mut parts = Vec::new();
        if chord.want_mod {
            parts.push("Ctrl");
        }
        if chord.want_alt {
            parts.push("Alt");
        }
        if chord.want_shift {
            parts.push("Shift");
        }
        parts.push(&key_display);
        parts.join("+")
    }
}

fn format_key_display(key: &str, is_macos: bool) -> String {
    match key {
        "enter" if is_macos => "⏎".to_owned(),
        "enter" => "Enter".to_owned(),
        "escape" if is_macos => "⎋".to_owned(),
        "escape" => "Esc".to_owned(),
        "backspace" if is_macos => "⌫".to_owned(),
        "backspace" => "Backspace".to_owned(),
        "delete" => "Delete".to_owned(),
        "space" => "Space".to_owned(),
        "tab" => "Tab".to_owned(),
        "up" => "↑".to_owned(),
        "down" => "↓".to_owned(),
        "left" => "←".to_owned(),
        "right" => "→".to_owned(),
        other => other.to_ascii_uppercase(),
    }
}

pub(crate) fn resolved_shortcut(overrides: &BTreeMap<String, String>, command_id: &str) -> String {
    if let Some(custom) = overrides.get(command_id) {
        if parse_chord(custom).is_some() {
            return custom.clone();
        }
    }
    find_command(command_id)
        .map(|cmd| cmd.default_shortcut.to_owned())
        .unwrap_or_default()
}

pub(crate) fn save_override(
    overrides: &mut BTreeMap<String, String>,
    command_id: &str,
    draft: &str,
) -> Result<(), String> {
    let Some(cmd) = find_command(command_id) else {
        return Err(format!("Unknown keybinding command: {command_id}"));
    };
    let trimmed = draft.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        overrides.remove(command_id);
        return Ok(());
    }
    let Some(parsed) = parse_chord(&trimmed) else {
        return Err(
            "Invalid shortcut. Use e.g. mod+k, mod+shift+p, mod+/, or f5 (non-F keys need a modifier).".to_owned(),
        );
    };
    let canonical = parsed.canonical_string();
    if parse_chord(cmd.default_shortcut).is_some_and(|def| def == parsed) {
        overrides.remove(command_id);
    } else {
        overrides.insert(command_id.to_owned(), canonical);
    }
    Ok(())
}

pub(crate) fn reset_one(overrides: &mut BTreeMap<String, String>, command_id: &str) -> bool {
    overrides.remove(command_id).is_some()
}

pub(crate) fn reset_all(overrides: &mut BTreeMap<String, String>) -> bool {
    if overrides.is_empty() {
        return false;
    }
    overrides.clear();
    true
}

pub(crate) fn find_conflicts(overrides: &BTreeMap<String, String>) -> Vec<(String, Vec<String>)> {
    let mut grouped: BTreeMap<ShortcutChord, (String, Vec<String>)> = BTreeMap::new();
    for cmd in CATALOG {
        let token = resolved_shortcut(overrides, cmd.id);
        let Some(chord) = parse_chord(&token) else {
            continue;
        };
        let label = chord.canonical_string();
        grouped
            .entry(chord)
            .or_insert_with(|| (label, Vec::new()))
            .1
            .push(cmd.id.to_owned());
    }
    grouped.into_values().filter(|(_, ids)| ids.len() > 1).collect()
}

pub(crate) fn conflict_command_ids(overrides: &BTreeMap<String, String>) -> BTreeSet<String> {
    find_conflicts(overrides).into_iter().flat_map(|(_, ids)| ids).collect()
}

pub(crate) fn conflict_peer_titles(overrides: &BTreeMap<String, String>, command_id: &str) -> Vec<&'static str> {
    find_conflicts(overrides)
        .into_iter()
        .filter(|(_, ids)| ids.iter().any(|id| id == command_id))
        .flat_map(|(_, ids)| ids)
        .filter(|id| id != command_id)
        .filter_map(|id| find_command(&id).map(|cmd| cmd.title))
        .collect()
}

/// Converts a live GPUI keystroke into a recordable shortcut chord (ignoring bare modifier presses or plain typing).
pub(crate) fn keystroke_to_chord(keystroke: &Keystroke, is_macos: bool) -> Option<ShortcutChord> {
    let want_mod = if is_macos {
        keystroke.modifiers.platform && !keystroke.modifiers.control
    } else {
        keystroke.modifiers.control && !keystroke.modifiers.platform
    };
    let want_shift = keystroke.modifiers.shift;
    let want_alt = keystroke.modifiers.alt;
    let raw_key = keystroke.key.trim().to_ascii_lowercase();
    let key = normalize_key_name(&raw_key)?;
    if !want_mod && !want_alt && !want_shift && !is_function_key(&key) {
        return None;
    }
    Some(ShortcutChord {
        key,
        want_mod,
        want_shift,
        want_alt,
    })
}

/// Resolves a keystroke against user overrides + catalog defaults, plus built-in F5 fallback.
pub(crate) fn match_keystroke_command(
    keystroke: &Keystroke,
    overrides: &BTreeMap<String, String>,
    is_macos: bool,
) -> Option<&'static str> {
    for cmd in CATALOG {
        let token = resolved_shortcut(overrides, cmd.id);
        if let Some(chord) = parse_chord(&token) {
            if chord.matches_keystroke(keystroke, is_macos) {
                return Some(cmd.id);
            }
        }
    }
    if parse_chord("alt+x").is_some_and(|chord| chord.matches_keystroke(keystroke, is_macos)) {
        return Some("query.run_all");
    }
    if keystroke.key.eq_ignore_ascii_case("f5") && !keystroke.modifiers.modified() {
        return Some("query.run");
    }
    None
}

#[cfg(test)]
#[path = "tests/keybindings_tests.rs"]
mod tests;
