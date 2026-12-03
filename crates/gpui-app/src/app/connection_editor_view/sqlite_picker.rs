use db_pro_protocol::UiDriver;
use gpui_kit::component::{
    ActiveTheme as _,
    button::{Button, ButtonVariants},
};
use gpui_kit::{AnyElement, AppContext as _, Context, IntoElement as _};

use super::{super::MigrationShell, super::connection_fields};
use crate::connection_editor::FieldInput;

pub(super) fn render_database_field(field: &FieldInput, cx: &mut Context<MigrationShell>) -> AnyElement {
    let browse_button = Button::new("sqlite-database-browse")
        .label("Browse…")
        .secondary()
        .on_click(cx.listener(|_, _, window, cx| {
            let window = window.window_handle();
            cx.spawn(async move |this, cx| {
                let file = rfd::AsyncFileDialog::new()
                    .set_title("Choose SQLite database file")
                    .pick_file()
                    .await;
                let Some(file) = file else {
                    return;
                };
                let path = file.path().to_str().map(str::to_owned);
                let _ = cx.update_window(window, |_, window, app| {
                    this.update(app, |this, app| {
                        apply_selected_path(this, path, window, app);
                        app.notify();
                    })
                });
            })
            .detach();
        }))
        .into_any_element();

    connection_fields::render_sqlite_database_field(field, browse_button, cx.theme().muted_foreground)
}

fn apply_selected_path(
    shell: &mut MigrationShell,
    path: Option<String>,
    window: &mut gpui_kit::Window,
    cx: &mut Context<MigrationShell>,
) {
    let Some(editor) = shell.editor.as_mut() else {
        return;
    };
    if editor.template.driver != UiDriver::Sqlite {
        return;
    }
    match path {
        Some(path) => editor.set_database_path(path, window, cx),
        None => editor.set_database_path_error("Selected path is not valid UTF-8".to_owned()),
    }
}
