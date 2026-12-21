use crate::app::tokens;
use db_pro_protocol::{UiConnectionDraft, UiDriver, UiSslMode};
use gpui_kit::component::{
    input::{Input, Textarea},
    label::Label,
    Sizable as _,
};
use gpui_kit::gpui::prelude::FluentBuilder as _;
use gpui_kit::{div, px, AnyElement, IntoElement as _, ParentElement as _, Styled as _};

use crate::connection_editor::{FieldInput, FieldKey, FieldState};

pub(super) fn field_visible(key: FieldKey, draft: &UiConnectionDraft) -> bool {
    match key {
        FieldKey::Name | FieldKey::Database | FieldKey::Group | FieldKey::Tags => true,
        FieldKey::MongoUri => draft.driver == UiDriver::MongoDb,
        FieldKey::Host | FieldKey::Port => !matches!(draft.driver, UiDriver::Sqlite | UiDriver::MongoDb),
        FieldKey::Username | FieldKey::Password => draft.driver != UiDriver::Sqlite,
        FieldKey::SshHost
        | FieldKey::SshPort
        | FieldKey::SshUser
        | FieldKey::SshPrivateKey
        | FieldKey::SshProfileId => {
            !matches!(draft.driver, UiDriver::Sqlite | UiDriver::MongoDb) && draft.ssh_tunnel_enabled
        }
        FieldKey::SslRootCertPath | FieldKey::SslClientCertPath | FieldKey::SslClientKeyPath => {
            !matches!(draft.driver, UiDriver::Sqlite | UiDriver::MongoDb) && draft.ssl_mode != UiSslMode::Disable
        }
        FieldKey::CloudPreset | FieldKey::CloudSnippet | FieldKey::CloudGuidance => {
            matches!(draft.driver, UiDriver::Postgres | UiDriver::Mysql)
        }
    }
}

pub(super) fn render_field(field: &FieldInput, driver: UiDriver) -> AnyElement {
    let control = render_field_control(field);
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .flex_1()
        .min_w(px(240.))
        .child(Label::new(field.key.label_for_driver(driver)))
        .child(control)
        .into_any_element()
}

pub(super) fn render_field_control(field: &FieldInput) -> AnyElement {
    match &field.state {
        FieldState::Single(state) => {
            let input = Input::new(state).small();
            if field.key == FieldKey::Password {
                input.mask_toggle().w_full().into_any_element()
            } else {
                input.w_full().into_any_element()
            }
        }
        FieldState::Multi(state) => Textarea::new(state).h(px(80.)).w_full().into_any_element(),
    }
}

pub(super) fn render_path_field(
    field: &FieldInput,
    driver: UiDriver,
    browse_button: AnyElement,
    muted_foreground: gpui_kit::gpui::Hsla,
) -> AnyElement {
    let FieldState::Single(state) = &field.state else {
        return render_field(field, driver);
    };
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .flex_1()
        .min_w(px(240.))
        .child(Label::new(field.key.label_for_driver(driver)))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w_full()
                .child(Input::new(state).small().flex_1())
                .child(browse_button),
        )
        .when(field.key == FieldKey::Database, |view| {
            view.child(
                div()
                    .text_size(tokens::text_caption())
                    .text_color(muted_foreground)
                    .child(
                        Label::new("Choose an existing file or enter a path to create one.")
                            .text_color(muted_foreground),
                    ),
            )
        })
        .into_any_element()
}

pub(super) fn validate_connection_draft(draft: &UiConnectionDraft) -> Result<(), String> {
    if draft.name.trim().is_empty() {
        return Err("Connection name is required".to_owned());
    }
    if draft.database.trim().is_empty() {
        return Err("Database name or file path is required".to_owned());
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
    if !matches!(draft.driver, UiDriver::Sqlite | UiDriver::MongoDb) {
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
