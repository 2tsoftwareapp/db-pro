use super::parts::button_label;
use db_pro_protocol::UiDriver;
use gpui_kit::component::{button::Button, ActiveTheme as _};
use gpui_kit::{AnyElement, AppContext as _, Context, IntoElement as _, ParentElement as _, Styled as _};

use super::{super::connection_fields, super::MigrationShell};
use crate::connection_editor::{FieldInput, FieldKey};

/// A path field with a Browse button, for SQLite, SSH private key, and TLS certificates.
pub(super) fn render_path_field(field: &FieldInput, driver: UiDriver, cx: &mut Context<MigrationShell>) -> AnyElement {
    let key = field.key;
    let (id, title) = match key {
        FieldKey::SshPrivateKey => ("ssh-private-key-browse", "Choose SSH private key"),
        FieldKey::SslRootCertPath => ("ssl-root-cert-browse", "Choose TLS root certificate"),
        FieldKey::SslClientCertPath => ("ssl-client-cert-browse", "Choose TLS client certificate"),
        FieldKey::SslClientKeyPath => ("ssl-client-key-browse", "Choose TLS client private key"),
        _ => ("sqlite-database-browse", "Choose SQLite database file"),
    };
    let browse_button = Button::new(id)
        .child(button_label("Browse"))
        .outline()
        .h_9()
        .px_2p5()
        .rounded(cx.theme().radius_lg)
        .bg(cx.theme().secondary)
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

    connection_fields::render_path_field(field, driver, browse_button, cx.theme())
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
        FieldKey::Database => matches!(editor.template.driver, UiDriver::Sqlite | UiDriver::DuckDb),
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
