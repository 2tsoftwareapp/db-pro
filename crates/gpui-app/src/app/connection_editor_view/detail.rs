//! Right column of the dialog: driver heading, tab switcher and the active panel.

use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    input::Enter,
    scroll::ScrollableElement as _,
    ActiveTheme as _, Sizable as _, StyledExt as _,
};
use gpui_kit::{
    div, AnyElement, Context, Focusable as _, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Styled as _, Window,
};

use crate::app::theme::driver_accent_color;
use crate::app::{tokens, MigrationShell};
use crate::connection_editor::{ConnectionEditor, ConnectionEditorTab, FieldState};

use super::catalog::{driver_icon, driver_key, DIALOG_DRIVERS};
use super::parts::{tile, TileKind};

const TABS: [(ConnectionEditorTab, &str); 3] = [
    (ConnectionEditorTab::General, "General"),
    (ConnectionEditorTab::SshSsl, "SSH / SSL"),
    (ConnectionEditorTab::Options, "Options"),
];

#[derive(Debug, PartialEq, Eq)]
enum EnterAction {
    Save,
    FillFields,
    Propagate,
}

fn enter_action(key: &Enter, uri_focused: bool, field_focused: bool) -> EnterAction {
    if key.shift || key.secondary {
        EnterAction::Propagate
    } else if uri_focused {
        EnterAction::FillFields
    } else if field_focused {
        EnterAction::Save
    } else {
        EnterAction::Propagate
    }
}

impl MigrationShell {
    pub(super) fn render_editor_detail(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let panel = match editor.active_tab {
            ConnectionEditorTab::General => self.render_general_tab(editor, cx),
            ConnectionEditorTab::SshSsl => self.render_ssh_tls_tab(editor, cx),
            ConnectionEditorTab::Options => self.render_options_tab(editor, cx),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .on_action(cx.listener(Self::handle_editor_enter))
            .child(self.render_detail_heading(editor, cx))
            .child(
                div().flex_1().min_h_0().overflow_y_scrollbar().child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .px_6()
                        .pt_4()
                        .pb_6()
                        .children(self.render_editor_result(editor, cx))
                        .child(panel),
                ),
            )
            .into_any_element()
    }

    // The Kit bubbles Enter from single-line inputs. The catalog is outside this
    // panel, and an open dropdown owns focus instead of its previous input.
    fn handle_editor_enter(&mut self, action: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else {
            return;
        };
        let uri_focused = editor.uri_input.focus_handle(cx).is_focused(window);
        let field_focused = editor.schema_include_input.focus_handle(cx).is_focused(window)
            || editor.schema_exclude_input.focus_handle(cx).is_focused(window)
            || editor.fields.iter().any(|field| match &field.state {
                FieldState::Single(input) => input.focus_handle(cx).is_focused(window),
                FieldState::Multi(_) => false,
            });
        match enter_action(action, uri_focused, field_focused) {
            EnterAction::Save => self.save_connection_editor(window, cx),
            EnterAction::FillFields => {
                if !self.confirm_discard && self.pending_connection.is_none() {
                    self.fill_connection_fields(window, cx);
                }
            }
            EnterAction::Propagate => cx.propagate(),
        }
    }

    fn render_detail_heading(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let driver = editor.template.driver;
        let label = DIALOG_DRIVERS
            .iter()
            .find(|(_, candidate)| *candidate == driver)
            .map_or("Database", |(label, _)| label);
        let accent = driver_accent_color(driver_key(driver), cx.theme());
        let subtitle = heading_subtitle(editor, cx);
        let tabs = render_tab_switch(editor.active_tab, cx);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .mx_6()
            .pt_6()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(tile(driver_icon(driver), accent, TileKind::Heading, cx))
                    .child(
                        div()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(tokens::text_title())
                                    .line_height(tokens::dialog_line_title())
                                    .font_semibold()
                                    .child(label),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_size(tokens::welcome_caption())
                                    .line_height(tokens::dialog_line_caption())
                                    .text_color(cx.theme().muted_foreground)
                                    .child(subtitle),
                            ),
                    ),
            )
            .child(tabs)
            .into_any_element()
    }
}

/// The design's segmented control: a bordered track with the active tab raised.
fn render_tab_switch(active: ConnectionEditorTab, cx: &mut Context<MigrationShell>) -> AnyElement {
    let mut track = div()
        .flex()
        .flex_shrink_0()
        .p_0p5()
        .gap_px()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().secondary);
    for (tab, label) in TABS {
        let (fill, text) = if tab == active {
            (cx.theme().secondary_active, cx.theme().foreground)
        } else {
            (cx.theme().transparent, cx.theme().muted_foreground)
        };
        track = track.child(
            Button::new(label)
                .ghost()
                .xsmall()
                .h(tokens::dialog_tab_height())
                .px_2()
                .bg(fill)
                .text_color(text)
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(editor) = &mut this.editor {
                        editor.active_tab = tab;
                        cx.notify();
                    }
                })),
        );
    }
    track.into_any_element()
}

/// What the open tab is about: the driver, the transport in use, or the target.
fn heading_subtitle(editor: &ConnectionEditor, cx: &Context<MigrationShell>) -> String {
    let draft = editor.draft(cx);
    let name = match draft.name.trim() {
        "" => "New connection",
        name => name,
    };
    match editor.active_tab {
        ConnectionEditorTab::General => "Bundled Rust driver".to_owned(),
        ConnectionEditorTab::SshSsl if draft.ssh_tunnel_enabled => format!("{name} \u{b7} SSH + TLS"),
        ConnectionEditorTab::SshSsl => format!("{name} \u{b7} TLS"),
        ConnectionEditorTab::Options if draft.host.is_empty() => name.to_owned(),
        ConnectionEditorTab::Options => format!("{name} \u{b7} {}:{}", draft.host, draft.port),
    }
}

#[cfg(test)]
#[path = "tests/detail_tests.rs"]
mod tests;
