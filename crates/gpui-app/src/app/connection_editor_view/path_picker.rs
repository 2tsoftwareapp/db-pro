use db_pro_protocol::UiDriver;
use gpui_kit::component::{
    button::{Button, ButtonVariants},
    ActiveTheme as _,
};
use gpui_kit::{AnyElement, AppContext as _, Context, IntoElement as _};

use super::{super::connection_fields, super::MigrationShell};
use crate::connection_editor::{FieldInput, FieldKey};

/// A path field with a Browse button, for the SQLite database and the SSH private key.
pub(super) fn render_path_field(field: &FieldInput, cx: &mut Context<MigrationShell>) -> AnyElement {
    let key = field.key;
    let title = if key == FieldKey::SshPrivateKey {
        "Choose SSH private key"
    } else {
        "Choose SQLite database file"
    };
    let browse_button = Button::new(if key == FieldKey::SshPrivateKey {
        "ssh-private-key-browse"
    } else {
        "sqlite-database-browse"
    })
    .label("Browse…")
    .secondary()
    .on_click(cx.listener(move |_, _, window, cx| {
        let window = window.window_handle();
        cx.spawn(async move |this, cx| {
            let file = rfd::AsyncFileDialog::new().set_title(title).pick_file().await;
            let Some(file) = file else {
                return;
            };
            let path = file.path().to_str().map(str::to_owned);
            let _ = cx.update_window(window, |_, window, app| {
                this.update(app, |this, app| {
                    apply_selected_path(this, key, path, window, app);
                    app.notify();
                })
            });
        })
        .detach();
    }))
    .into_any_element();

    connection_fields::render_path_field(field, browse_button, cx.theme().muted_foreground)
}

fn apply_selected_path(
    shell: &mut MigrationShell,
    key: FieldKey,
    path: Option<String>,
    window: &mut gpui_kit::Window,
    cx: &mut Context<MigrationShell>,
) {
    let Some(editor) = shell.editor.as_mut() else {
        return;
    };
    // The driver or tunnel toggle may have changed while the dialog was open.
    let applies = match key {
        FieldKey::Database => editor.template.driver == UiDriver::Sqlite,
        key => connection_fields::field_visible(key, &editor.template),
    };
    if !applies {
        return;
    }
    match path {
        Some(path) => editor.set_path(key, path, window, cx),
        None => editor.set_path_error("Selected path is not valid UTF-8".to_owned()),
    }
}
