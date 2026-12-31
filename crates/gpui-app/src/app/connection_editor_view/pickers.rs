//! Toggles and the colour tag picker of the connection dialog.

use crate::app::tokens;
use crate::app::MigrationShell;
use crate::connection_editor::{ConnectionColorTag, ConnectionEditor};
use gpui_kit::component::{checkbox::Checkbox, tooltip::Tooltip, ActiveTheme as _};
use gpui_kit::{
    accesskit::Role, div, AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _,
};

impl MigrationShell {
    pub(super) fn render_color_tag_picker(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div()
            .id("connection-colour")
            .role(Role::ListBox)
            .aria_label("Connection colour")
            .flex()
            .items_center()
            .gap_1()
            .h_9();
        for tag in ConnectionColorTag::ALL {
            let label = tag.label();
            let selected = editor.color_tag == tag;
            let fill = tag.swatch_color(cx.theme()).unwrap_or(cx.theme().secondary);
            let ring = if selected {
                cx.theme().foreground
            } else {
                cx.theme().border
            };
            row = row.child(
                div()
                    .id(format!("ds-color-tag-{tag:?}"))
                    .role(Role::ListBoxOption)
                    .aria_label(label)
                    .aria_selected(selected)
                    .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
                    .size_4()
                    .rounded_full()
                    .bg(fill)
                    .border_1()
                    .border_color(ring)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.color_tag = tag;
                        }
                        cx.notify();
                    })),
            );
        }
        row.into_any_element()
    }

    pub(super) fn render_ssh_toggle(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        Checkbox::new("connection-ssh-enabled")
            .text_size(tokens::welcome_ui())
            .line_height(tokens::dialog_line_body())
            .label("Use SSH tunnel")
            .checked(editor.template.ssh_tunnel_enabled)
            .on_change(cx.listener(|this, value, _, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.template.ssh_tunnel_enabled = *value;
                    editor.test_valid = false;
                }
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn render_sqlite_options(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        Checkbox::new("connection-create-if-missing")
            .text_size(tokens::welcome_ui())
            .line_height(tokens::dialog_line_body())
            .label("Create SQLite database file if missing")
            .checked(editor.template.create_if_missing)
            .on_change(cx.listener(|this, value, _, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.template.create_if_missing = *value;
                }
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn render_read_only(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        Checkbox::new("connection-readonly")
            .text_size(tokens::welcome_ui())
            .line_height(tokens::dialog_line_body())
            .label("Read-only mode")
            .checked(editor.template.readonly)
            .on_change(cx.listener(|this, value, _, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.template.readonly = *value;
                    editor.test_valid = false;
                }
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn render_favorite(&self, editor: &ConnectionEditor, cx: &mut Context<Self>) -> AnyElement {
        Checkbox::new("connection-favorite")
            .text_size(tokens::welcome_ui())
            .line_height(tokens::dialog_line_body())
            .label("Favorite")
            .checked(editor.template.favorite)
            .on_change(cx.listener(|this, value, _, cx| {
                if let Some(editor) = &mut this.editor {
                    editor.template.favorite = *value;
                    editor.test_valid = false;
                }
                cx.notify();
            }))
            .into_any_element()
    }
}
