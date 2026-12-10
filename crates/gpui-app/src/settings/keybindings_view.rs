//! Searchable Keybindings editor with conflict badges, inline shortcut editing, and reset actions.

use crate::app::tokens;
use db_pro_core::domain::history::Settings;
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::label::Label;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    ActiveTheme as _, Disableable as _, Sizable as _,
};
use gpui_kit::{
    div, px, AnyElement, Context, InteractiveElement as _, IntoElement as _, KeyDownEvent, ParentElement as _,
    Styled as _,
};

use super::SettingsPanel;
use crate::app::i18n::tr;
use crate::app::keybindings::{
    conflict_command_ids, conflict_peer_titles, default_keybinding_catalog, format_chord_label, keystroke_to_chord,
    parse_chord, resolved_shortcut, KeybindingCommand,
};

impl SettingsPanel {
    pub(super) fn render_keybindings_section(&self, settings: &Settings, cx: &mut Context<Self>) -> AnyElement {
        let filter = self
            .keybindings_search_input
            .as_ref()
            .map(|input| input.read(cx).value().trim().to_ascii_lowercase())
            .unwrap_or_default();
        let conflicts = conflict_command_ids(&settings.keybindings);
        let has_overrides = !settings.keybindings.is_empty();

        let mut box_view = GroupBox::new()
            .outline()
            .title(tr("settings.section_keybindings"))
            .child(self.render_keybindings_toolbar(conflicts.len(), has_overrides, cx));

        let mut rows = div().flex().flex_col().gap_1p5();
        let mut matched = 0usize;
        for cmd in default_keybinding_catalog() {
            let resolved = resolved_shortcut(&settings.keybindings, cmd.id);
            if !matches_filter(*cmd, &resolved, &filter) {
                continue;
            }
            matched += 1;
            let peers = conflict_peer_titles(&settings.keybindings, cmd.id);
            let is_overridden = settings.keybindings.contains_key(cmd.id);
            rows = rows.child(self.render_keybinding_row(*cmd, &resolved, &peers, is_overridden, cx));
        }
        if matched == 0 {
            rows = rows.child(
                div()
                    .py_6()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().muted_foreground)
                    .child(Label::new(tr("gpui.keybindings_empty")).text_color(cx.theme().muted_foreground)),
            );
        }

        box_view = box_view.child(rows);
        box_view.into_any_element()
    }

    fn render_keybindings_toolbar(
        &self,
        conflict_count: usize,
        has_overrides: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let search = self
            .keybindings_search_input
            .as_ref()
            .map(|input| div().flex_1().child(Input::new(input)).into_any_element())
            .unwrap_or_else(|| div().flex_1().into_any_element());

        let mut col = div().flex().flex_col().gap_2().child(
            div().flex().items_center().gap_2().child(search).child(
                Button::new("keybindings-reset-all")
                    .secondary()
                    .small()
                    .label(tr("gpui.keybindings_reset_all"))
                    .disabled(!has_overrides || self.loading || self.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.reset_all_keybindings(cx))),
            ),
        );

        if conflict_count > 0 {
            let warning_text = rust_i18n::t!("gpui.keybindings_conflicts", count = conflict_count).to_string();
            col = col.child(
                div()
                    .px_2p5()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().warning)
                    .text_size(tokens::text_caption())
                    .text_color(cx.theme().warning)
                    .child(Label::new(warning_text).text_color(cx.theme().warning)),
            );
        }
        col.into_any_element()
    }

    fn render_keybinding_row(
        &self,
        cmd: KeybindingCommand,
        resolved: &str,
        conflict_peers: &[&'static str],
        is_overridden: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_conflict = !conflict_peers.is_empty();
        let editing = self.keybinding_edit_id.as_deref() == Some(cmd.id);
        let right = if editing {
            self.render_editing_controls(cmd, cx)
        } else {
            self.render_readonly_controls(cmd, resolved, conflict_peers, is_overridden, cx)
        };

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_2p5()
            .py_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(if is_conflict {
                cx.theme().warning
            } else {
                cx.theme().border
            })
            .child(
                div().flex().flex_col().gap_0p5().child(Label::new(cmd.title)).child(
                    div()
                        .text_size(tokens::text_badge())
                        .text_color(cx.theme().muted_foreground)
                        .child(Label::new(cmd.id).text_color(cx.theme().muted_foreground)),
                ),
            )
            .child(right)
            .into_any_element()
    }

    fn render_readonly_controls(
        &self,
        cmd: KeybindingCommand,
        resolved: &str,
        conflict_peers: &[&'static str],
        is_overridden: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_macos = cx.platform_info().is_mac();
        let kbd = match parse_chord(resolved) {
            Some(chord) => Kbd::new(chord.to_keystroke(is_macos)),
            None => Kbd::label(format_chord_label(resolved, is_macos)),
        };
        let resolved_owned = resolved.to_owned();
        let cmd_id = cmd.id;

        let mut row = div().flex().items_center().gap_1p5();
        if !conflict_peers.is_empty() {
            let label = format!("{} {}", tr("gpui.keybindings_conflict_with"), conflict_peers.join(", "));
            row = row.child(
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().secondary)
                    .text_size(tokens::text_badge())
                    .text_color(cx.theme().warning)
                    .child(Label::new(label).text_color(cx.theme().warning)),
            );
        }
        row = row.child(kbd).child(
            Button::new(format!("kb-edit-{cmd_id}"))
                .secondary()
                .xsmall()
                .label(tr("common.edit"))
                .disabled(self.loading || self.saving)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.begin_edit_keybinding(cmd_id, &resolved_owned, window, cx);
                })),
        );
        if is_overridden {
            row = row.child(
                Button::new(format!("kb-reset-{cmd_id}"))
                    .ghost()
                    .xsmall()
                    .label(tr("common.reset"))
                    .disabled(self.loading || self.saving)
                    .on_click(cx.listener(move |this, _, _, cx| this.reset_keybinding(cmd_id, cx))),
            );
        }
        row.into_any_element()
    }

    fn render_editing_controls(&self, cmd: KeybindingCommand, cx: &mut Context<Self>) -> AnyElement {
        let cmd_id = cmd.id;
        let is_macos = cx.platform_info().is_mac();
        let input = self
            .keybinding_edit_input
            .as_ref()
            .map(|input| div().w(px(190.)).child(Input::new(input)).into_any_element())
            .unwrap_or_else(|| div().into_any_element());
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.cancel_edit_keybinding(cx);
                } else if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
                    cx.stop_propagation();
                    this.commit_keybinding_edit(cmd_id, cx);
                } else if let Some(chord) = keystroke_to_chord(&event.keystroke, is_macos) {
                    cx.stop_propagation();
                    this.record_keybinding_chord(&chord.canonical_string(), window, cx);
                }
            }))
            .child(input)
            .child(
                Button::new(format!("kb-save-{cmd_id}"))
                    .primary()
                    .xsmall()
                    .label(tr("common.save"))
                    .disabled(self.loading || self.saving)
                    .on_click(cx.listener(move |this, _, _, cx| this.commit_keybinding_edit(cmd_id, cx))),
            )
            .child(
                Button::new(format!("kb-cancel-{cmd_id}"))
                    .ghost()
                    .xsmall()
                    .label(tr("common.cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_edit_keybinding(cx))),
            )
            .into_any_element()
    }
}

fn matches_filter(cmd: KeybindingCommand, resolved: &str, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    cmd.title.to_ascii_lowercase().contains(filter)
        || cmd.id.to_ascii_lowercase().contains(filter)
        || resolved.to_ascii_lowercase().contains(filter)
}
