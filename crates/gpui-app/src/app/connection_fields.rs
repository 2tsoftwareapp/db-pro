use crate::app::theme::surface_lowest;
use crate::app::tokens;
use db_pro_protocol::{UiConnectionDraft, UiDriver, UiSslMode};
use gpui_kit::component::{
    input::{Input, Textarea},
    label::Label,
};
use gpui_kit::component::{StyledExt as _, Theme};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, IntoElement as _, ParentElement as _, Styled as _};

use crate::connection_editor::{FieldInput, FieldKey, FieldState};

pub(super) fn field_visible(key: FieldKey, draft: &UiConnectionDraft) -> bool {
    match key {
        FieldKey::Name | FieldKey::Database | FieldKey::Group | FieldKey::Tags => true,
        FieldKey::MongoUri => draft.driver == UiDriver::MongoDb,
        FieldKey::Host | FieldKey::Port => {
            !matches!(draft.driver, UiDriver::Sqlite | UiDriver::DuckDb | UiDriver::MongoDb)
        }
        FieldKey::Username => !matches!(draft.driver, UiDriver::Sqlite | UiDriver::DuckDb),
        FieldKey::Password => {
            !matches!(draft.driver, UiDriver::Sqlite | UiDriver::DuckDb)
                && !draft.auth_kind.eq_ignore_ascii_case("none")
        }
        FieldKey::SshHost
        | FieldKey::SshPort
        | FieldKey::SshUser
        | FieldKey::SshPrivateKey
        | FieldKey::SshProfileId => {
            !matches!(draft.driver, UiDriver::Sqlite | UiDriver::DuckDb | UiDriver::MongoDb) && draft.ssh_tunnel_enabled
        }
        FieldKey::SslRootCertPath | FieldKey::SslClientCertPath | FieldKey::SslClientKeyPath => {
            !matches!(draft.driver, UiDriver::Sqlite | UiDriver::DuckDb | UiDriver::MongoDb)
                && draft.ssl_mode != UiSslMode::Disable
        }
        FieldKey::CloudPreset | FieldKey::CloudSnippet | FieldKey::CloudGuidance => {
            matches!(draft.driver, UiDriver::Postgres | UiDriver::Mysql)
        }
    }
}

/// The bare input for `field`, filled with `fill` so it reads as a well inside its card.
pub(super) fn render_field_control(field: &FieldInput, theme: &Theme) -> AnyElement {
    let (fill, radius) = (surface_lowest(theme), theme.radius_lg);
    match &field.state {
        FieldState::Single(state) => {
            // Inputs size their own text, so it is set here rather than on a wrapper.
            let size = if matches!(field.key, FieldKey::Name | FieldKey::Group | FieldKey::Tags) {
                tokens::welcome_ui()
            } else {
                tokens::welcome_caption()
            };
            let input = Input::new(state).h_9().rounded(radius).bg(fill).text_size(size);
            if field.key == FieldKey::Password {
                input.mask_toggle().w_full().into_any_element()
            } else {
                input.w_full().into_any_element()
            }
        }
        FieldState::Multi(state) => Textarea::new(state)
            .h(px(80.))
            .w_full()
            .rounded(radius)
            .bg(fill)
            .into_any_element(),
    }
}

pub(super) fn render_path_field(
    field: &FieldInput,
    driver: UiDriver,
    browse_button: AnyElement,
    theme: &Theme,
) -> AnyElement {
    let (muted, fill) = (theme.muted_foreground, surface_lowest(theme));
    let radius = theme.radius_lg;
    let FieldState::Single(state) = &field.state else {
        return render_field_control(field, theme);
    };
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .flex_1()
        .min_w(px(240.))
        .text_size(tokens::welcome_caption())
        .child(
            div()
                .line_height(tokens::dialog_line_label())
                .font_medium()
                .text_color(muted)
                .child(field.key.label_for_driver(driver)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(
                    div().flex_1().font_family(theme.mono_font_family.clone()).child(
                        Input::new(state)
                            .h_9()
                            .rounded(radius)
                            .bg(fill)
                            .text_size(tokens::welcome_caption()),
                    ),
                )
                .child(browse_button),
        )
        .when(field.key == FieldKey::Database, |view| {
            view.child(
                div()
                    .text_color(muted)
                    .child(Label::new("Choose an existing file or enter a path to create one.").text_color(muted)),
            )
        })
        .into_any_element()
}

pub(super) fn validate_connection_draft(draft: &UiConnectionDraft) -> Result<(), String> {
    if draft.name.trim().is_empty() {
        return Err("Connection name is required".to_owned());
    }
    let database = draft.database.trim();
    if database.is_empty() {
        return Err("Database name or file path is required".to_owned());
    }
    if draft.driver == UiDriver::Sqlite {
        validate_sqlite_path(draft, database)?;
    }
    if draft.driver == UiDriver::MongoDb {
        let (_, username, password) =
            db_pro_core::domain::connection::MongoConnectionOptions::from_uri_input(&draft.mongo_uri)
                .map_err(|error| error.message)?;
        if username
            .as_ref()
            .is_some_and(|username| !draft.username.is_empty() && draft.username != *username)
            || password
                .as_ref()
                .is_some_and(|password| !draft.password.is_empty() && draft.password != *password)
        {
            return Err("MongoDB URI credentials differ from the separate fields".into());
        }
    }
    if !matches!(draft.driver, UiDriver::Sqlite | UiDriver::DuckDb | UiDriver::MongoDb) {
        if draft.host.trim().is_empty() {
            return Err("Host is required".to_owned());
        }
        if draft.username.trim().is_empty() {
            return Err("Username is required".to_owned());
        }
        if !matches!(draft.port.parse::<u16>(), Ok(port) if port > 0) {
            return Err("Port must be a number from 1 to 65535".to_owned());
        }
    }
    if draft.ssh_tunnel_enabled {
        if draft.driver == UiDriver::MongoDb {
            return Err("MongoDB SSH tunneling is not implemented".into());
        }
        if draft.ssh_host.trim().is_empty()
            || draft.ssh_user.trim().is_empty()
            || draft.ssh_private_key.trim().is_empty()
        {
            return Err("SSH host, user and private key path are required".to_owned());
        }
        if !matches!(draft.ssh_port.parse::<u16>(), Ok(port) if port > 0) {
            return Err("SSH port must be a number from 1 to 65535".to_owned());
        }
    }
    Ok(())
}

fn validate_sqlite_path(draft: &UiConnectionDraft, database: &str) -> Result<(), String> {
    if (draft.create_if_missing && !draft.readonly)
        || database.eq_ignore_ascii_case(":memory:")
        || database.eq_ignore_ascii_case("memory:")
        || database.starts_with("file:")
        || std::path::Path::new(database).exists()
    {
        return Ok(());
    }
    Err(
        "SQLite database file does not exist. Choose an existing file or turn on \
         \"Create SQLite database file if missing\"."
            .into(),
    )
}

#[cfg(test)]
#[path = "tests/connection_fields_tests.rs"]
mod tests;
