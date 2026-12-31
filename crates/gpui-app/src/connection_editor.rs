use db_pro_core::domain::cloud_presets::parse_connection_snippet;
use db_pro_core::domain::connection::{DriverType, SslMode};
use db_pro_protocol::{UiConnectionDraft, UiDriver, UiSslMode};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::Theme;
use gpui_kit::{App, AppContext as _, Context, Entity, Hsla, Window};

use crate::app::preferences::AppSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldKey {
    Name,
    MongoUri,
    Host,
    Port,
    Database,
    Username,
    Password,
    Group,
    Tags,
    SshHost,
    SshPort,
    SshUser,
    SshPrivateKey,
    SshProfileId,
    SslRootCertPath,
    SslClientCertPath,
    SslClientKeyPath,
    CloudPreset,
    CloudSnippet,
    CloudGuidance,
}

impl FieldKey {
    pub(crate) const ALL: [Self; 20] = [
        Self::Name,
        Self::MongoUri,
        Self::Host,
        Self::Port,
        Self::Database,
        Self::Username,
        Self::Password,
        Self::Group,
        Self::Tags,
        Self::SshHost,
        Self::SshPort,
        Self::SshUser,
        Self::SshPrivateKey,
        Self::SshProfileId,
        Self::SslRootCertPath,
        Self::SslClientCertPath,
        Self::SslClientKeyPath,
        Self::CloudPreset,
        Self::CloudSnippet,
        Self::CloudGuidance,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::MongoUri => "MongoDB URI (standard or SRV)",
            Self::Host => "Host",
            Self::Port => "Port",
            Self::Database => "Database or file path",
            Self::Username => "User",
            Self::Password => "Password",
            Self::Group => "Group",
            Self::Tags => "Tags (comma separated)",
            Self::SshHost => "SSH host",
            Self::SshPort => "SSH port",
            Self::SshUser => "SSH user",
            Self::SshPrivateKey => "SSH private key path",
            Self::SshProfileId => "SSH profile ID",
            Self::SslRootCertPath => "TLS root certificate path",
            Self::SslClientCertPath => "TLS client certificate path",
            Self::SslClientKeyPath => "TLS client key path",
            Self::CloudPreset => "Cloud preset key",
            Self::CloudSnippet => "Connection URI or provider snippet",
            Self::CloudGuidance => "Cloud connection guidance",
        }
    }

    pub(crate) fn label_for_driver(self, driver: UiDriver) -> &'static str {
        if self == Self::Database {
            return match driver {
                UiDriver::Sqlite => "SQLite file path",
                UiDriver::DuckDb => "DuckDB file path",
                _ => "Database",
            };
        }
        self.label()
    }

    fn placeholder(self, editing: bool) -> &'static str {
        match self {
            Self::Name => "Production analytics",
            Self::MongoUri => "mongodb://localhost:27017/",
            Self::Host => "db.example.com",
            Self::Port => "5432",
            Self::Database => "Database",
            Self::Username => "Database user",
            Self::Password if editing => "Unchanged if blank",
            Self::Password => "Password",
            Self::Group => "Team or project",
            Self::Tags => "analytics, reporting",
            Self::SshHost => "bastion.example.com",
            Self::SshPort => "22",
            Self::SshUser => "SSH user",
            Self::SshPrivateKey => "/path/to/id_ed25519",
            Self::SshProfileId => "Optional saved profile ID",
            Self::SslRootCertPath => "/path/to/root.crt",
            Self::SslClientCertPath => "/path/to/client.crt",
            Self::SslClientKeyPath => "/path/to/client.key",
            Self::CloudPreset => "aws_rds:postgres",
            Self::CloudSnippet => "Paste a connection URI or provider snippet",
            Self::CloudGuidance => "Provider-specific notes",
        }
    }

    fn multiline(self) -> bool {
        matches!(self, Self::CloudSnippet | Self::CloudGuidance)
    }

    fn secret(self) -> bool {
        self == Self::Password
    }

    fn read(self, draft: &UiConnectionDraft) -> String {
        match self {
            Self::Name => draft.name.clone(),
            Self::MongoUri => draft.mongo_uri.clone(),
            Self::Host => draft.host.clone(),
            Self::Port => draft.port.clone(),
            Self::Database => draft.database.clone(),
            Self::Username => draft.username.clone(),
            Self::Password => draft.password.clone(),
            Self::Group => draft.group.clone(),
            Self::Tags => draft
                .tags
                .split(',')
                .map(str::trim)
                .filter(|tag| !tag.eq_ignore_ascii_case(SESSION_TAG) && ConnectionColorTag::from_tag(tag).is_none())
                .collect::<Vec<_>>()
                .join(", "),
            Self::SshHost => draft.ssh_host.clone(),
            Self::SshPort => draft.ssh_port.clone(),
            Self::SshUser => draft.ssh_user.clone(),
            Self::SshPrivateKey => draft.ssh_private_key.clone(),
            Self::SshProfileId => draft.ssh_profile_id.clone(),
            Self::SslRootCertPath => draft.ssl_root_cert_path.clone(),
            Self::SslClientCertPath => draft.ssl_client_cert_path.clone(),
            Self::SslClientKeyPath => draft.ssl_client_key_path.clone(),
            Self::CloudPreset => draft.cloud_preset.clone(),
            Self::CloudSnippet => draft.cloud_snippet.clone(),
            Self::CloudGuidance => draft.cloud_guidance.clone(),
        }
    }

    fn write(self, draft: &mut UiConnectionDraft, value: String) {
        match self {
            Self::Name => draft.name = value,
            Self::MongoUri => draft.mongo_uri = value,
            Self::Host => draft.host = value,
            Self::Port => draft.port = value,
            Self::Database => draft.database = value,
            Self::Username => draft.username = value,
            Self::Password => draft.password = value,
            Self::Group => draft.group = value,
            Self::Tags => draft.tags = value,
            Self::SshHost => draft.ssh_host = value,
            Self::SshPort => draft.ssh_port = value,
            Self::SshUser => draft.ssh_user = value,
            Self::SshPrivateKey => draft.ssh_private_key = value,
            Self::SshProfileId => draft.ssh_profile_id = value,
            Self::SslRootCertPath => draft.ssl_root_cert_path = value,
            Self::SslClientCertPath => draft.ssl_client_cert_path = value,
            Self::SslClientKeyPath => draft.ssl_client_key_path = value,
            Self::CloudPreset => draft.cloud_preset = value,
            Self::CloudSnippet => draft.cloud_snippet = value,
            Self::CloudGuidance => draft.cloud_guidance = value,
        }
    }
}

#[derive(Clone)]
pub(crate) enum FieldState {
    Single(Entity<InputState>),
    Multi(Entity<TextareaState>),
}

#[derive(Clone)]
pub(crate) struct FieldInput {
    pub(crate) key: FieldKey,
    pub(crate) state: FieldState,
}

/// Driver families the dialog's catalog can be narrowed to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum DriverGroup {
    #[default]
    All,
    Sql,
    NoSql,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ConnectionEditorTab {
    #[default]
    General,
    SshSsl,
    Options,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum SavePasswordMode {
    #[default]
    Forever,
    Session,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ConnectionColorTag {
    #[default]
    None,
    Blue,
    Green,
    Amber,
    Red,
    Purple,
    Teal,
}

impl ConnectionColorTag {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::None => "No colour",
            Self::Blue => "Blue",
            Self::Green => "Green",
            Self::Amber => "Amber",
            Self::Red => "Red",
            Self::Purple => "Purple",
            Self::Teal => "Teal",
        }
    }

    fn name(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Blue => Some("blue"),
            Self::Green => Some("green"),
            Self::Amber => Some("amber"),
            Self::Red => Some("red"),
            Self::Purple => Some("purple"),
            Self::Teal => Some("teal"),
        }
    }

    fn from_tag(tag: &str) -> Option<Self> {
        let name = tag.strip_prefix(COLOR_PREFIX)?;
        Self::ALL.into_iter().find(|color| color.name() == Some(name))
    }

    pub(crate) const ALL: [Self; 7] = [
        Self::None,
        Self::Blue,
        Self::Green,
        Self::Amber,
        Self::Red,
        Self::Purple,
        Self::Teal,
    ];

    pub(crate) fn swatch_color(self, theme: &Theme) -> Option<Hsla> {
        match self {
            Self::None => None,
            Self::Blue => Some(theme.primary),
            Self::Green => Some(theme.success),
            Self::Amber => Some(theme.warning),
            Self::Red => Some(theme.danger),
            Self::Purple => Some(theme.magenta),
            Self::Teal => Some(theme.info),
        }
    }
}

// As with cloud presets, profile tags survive both directions of the draft protocol.
// Only preferences belong here. The password stays in its dedicated field.
const SESSION_TAG: &str = "auth:session-password";
const COLOR_PREFIX: &str = "db-pro:color:";

fn profile_options(draft: &UiConnectionDraft) -> (SavePasswordMode, ConnectionColorTag) {
    let mut tags = draft.tags.split(',').map(str::trim);
    let mode = if tags.clone().any(|tag| tag.eq_ignore_ascii_case(SESSION_TAG)) {
        SavePasswordMode::Session
    } else {
        SavePasswordMode::Forever
    };
    (mode, tags.find_map(ConnectionColorTag::from_tag).unwrap_or_default())
}

fn set_profile_options(draft: &mut UiConnectionDraft, mode: SavePasswordMode, color: ConnectionColorTag) {
    let mut tags = FieldKey::Tags.read(draft);
    let mut append = |tag: &str| {
        if !tags.is_empty() {
            tags.push_str(", ");
        }
        tags.push_str(tag);
    };
    if mode == SavePasswordMode::Session {
        append(SESSION_TAG);
    }
    if let Some(name) = color.name() {
        append(&format!("{COLOR_PREFIX}{name}"));
    }
    draft.tags = tags;
}

fn verified_draft(submitted: UiConnectionDraft, current: &UiConnectionDraft) -> Option<UiConnectionDraft> {
    (submitted == *current).then_some(submitted)
}

#[derive(Clone)]
pub(crate) struct ConnectionEditor {
    pub(crate) template: UiConnectionDraft,
    pub(crate) driver_group: DriverGroup,
    /// Index into the currently filtered driver list that Up/Down/Enter in the
    /// catalog search operate on; clamped to bounds on every keypress rather
    /// than reset on every keystroke, so it is not tied to the exact query text.
    pub(crate) catalog_cursor: usize,
    pub(crate) active_tab: ConnectionEditorTab,
    pub(crate) url_only_mode: bool,
    pub(crate) save_password_mode: SavePasswordMode,
    pub(crate) color_tag: ConnectionColorTag,
    pub(crate) fields: Vec<FieldInput>,
    pub(crate) uri_input: Entity<InputState>,
    pub(crate) driver_filter_input: Entity<InputState>,
    pub(crate) schema_include_input: Entity<InputState>,
    pub(crate) schema_exclude_input: Entity<InputState>,
    pub(crate) uri_error: Option<String>,
    pub(crate) editing_id: Option<String>,
    pub(crate) baseline: UiConnectionDraft,
    pub(crate) error: Option<String>,
    pub(crate) test_valid: bool,
    tested_draft: Option<UiConnectionDraft>,
}

impl ConnectionEditor {
    pub(crate) fn new<T: 'static>(
        draft: UiConnectionDraft,
        editing_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Self {
        let (save_password_mode, color_tag) = profile_options(&draft);
        let fields = build_field_inputs(&draft, editing_id.is_some(), window, cx);
        let uri_input = cx
            .new(|cx| InputState::new(window, cx).placeholder("postgres://user:pass@host:5432/dbname?sslmode=require"));
        let driver_filter_input = cx.new(|cx| InputState::new(window, cx).placeholder("Search drivers…"));
        let (inc, exc) = read_saved_schema_filter(editing_id.as_deref(), cx);
        let schema_include_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. public, app_*")
                .default_value(inc)
        });
        let schema_exclude_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("e.g. pg_*, tmp_*")
                .default_value(exc)
        });
        Self {
            template: draft.clone(),
            driver_group: DriverGroup::All,
            catalog_cursor: 0,
            active_tab: ConnectionEditorTab::General,
            url_only_mode: false,
            save_password_mode,
            color_tag,
            fields,
            uri_input,
            driver_filter_input,
            schema_include_input,
            schema_exclude_input,
            uri_error: None,
            editing_id,
            baseline: draft,
            error: None,
            test_valid: false,
            tested_draft: None,
        }
    }

    pub(crate) fn draft(&self, cx: &App) -> UiConnectionDraft {
        let mut draft = self.template.clone();
        for field in &self.fields {
            let value = match &field.state {
                FieldState::Single(state) if field.key.secret() => state.read(cx).unmask_value().to_string(),
                FieldState::Single(state) => state.read(cx).value().to_string(),
                FieldState::Multi(state) => state.read(cx).value().to_string(),
            };
            field.key.write(&mut draft, value);
        }
        if self.url_only_mode {
            apply_parsed_uri_to_draft(self.uri_input.read(cx).value().trim(), &mut draft);
        }
        set_profile_options(&mut draft, self.save_password_mode, self.color_tag);
        normalize_draft(&mut draft);
        draft
    }

    pub(crate) fn is_dirty(&self, cx: &App) -> bool {
        self.draft(cx) != self.baseline
    }

    pub(crate) fn set_tested(&mut self, submitted: UiConnectionDraft, cx: &App) {
        self.tested_draft = verified_draft(submitted, &self.draft(cx));
        self.test_valid = self.tested_draft.is_some();
    }

    /// Writes a path chosen in a file dialog and invalidates the last connection test.
    pub(crate) fn set_path<T: 'static>(
        &mut self,
        key: FieldKey,
        path: String,
        window: &mut Window,
        cx: &mut Context<T>,
    ) {
        let Some(field) = self.fields.iter().find(|field| field.key == key) else {
            return;
        };
        let FieldState::Single(state) = &field.state else {
            return;
        };
        state.update(cx, |state, cx| state.set_value(path, window, cx));
        self.error = None;
        self.test_valid = false;
        self.tested_draft = None;
    }

    pub(crate) fn set_path_error(&mut self, message: String) {
        self.error = Some(message);
        self.test_valid = false;
        self.tested_draft = None;
    }

    pub(crate) fn test_matches_current(&self, cx: &App) -> bool {
        self.tested_draft.as_ref() == Some(&self.draft(cx))
    }

    pub(crate) fn reset<T: 'static>(
        &mut self,
        draft: UiConnectionDraft,
        editing_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<T>,
    ) {
        for field in &self.fields {
            let value = field.key.read(&draft);
            match &field.state {
                FieldState::Single(state) => state.update(cx, |state, cx| {
                    if field.key == FieldKey::Password {
                        state.set_placeholder(field.key.placeholder(editing_id.is_some()), window, cx);
                    }
                    state.set_value(value, window, cx);
                }),
                FieldState::Multi(state) => state.update(cx, |state, cx| state.set_value(value, window, cx)),
            }
        }
        let (inc, exc) = read_saved_schema_filter(editing_id.as_deref(), cx);
        self.schema_include_input
            .update(cx, |state, cx| state.set_value(inc, window, cx));
        self.schema_exclude_input
            .update(cx, |state, cx| state.set_value(exc, window, cx));
        self.uri_input.update(cx, |state, cx| state.set_value("", window, cx));
        self.uri_error = None;
        self.url_only_mode = false;
        self.active_tab = ConnectionEditorTab::General;
        self.driver_group = DriverGroup::All;
        self.catalog_cursor = 0;
        (self.save_password_mode, self.color_tag) = profile_options(&draft);
        self.template = draft.clone();
        self.baseline = draft;
        self.editing_id = editing_id;
        self.error = None;
        self.test_valid = false;
        self.tested_draft = None;
    }

    pub(crate) fn set_url_only_mode<T: 'static>(&mut self, enabled: bool, window: &mut Window, cx: &mut Context<T>) {
        if self.url_only_mode == enabled {
            return;
        }
        if enabled {
            if self.uri_input.read(cx).value().trim().is_empty() {
                let preview = format_connection_url_preview(&self.draft(cx));
                self.uri_input
                    .update(cx, |state, cx| state.set_value(preview, window, cx));
            }
        } else if !self.uri_input.read(cx).value().trim().is_empty() {
            let _ = self.apply_uri_input(window, cx);
        }
        self.url_only_mode = enabled;
        self.uri_error = None;
        self.error = None;
        self.test_valid = false;
        self.tested_draft = None;
    }

    pub(crate) fn switch_driver<T: 'static>(&mut self, driver: UiDriver, window: &mut Window, cx: &mut Context<T>) {
        let previous_driver = self.template.driver;
        self.template.driver = driver;
        if driver_category_changed(previous_driver, driver) {
            self.write_single_field(FieldKey::Database, String::new(), window, cx);
        }
        // A cloud preset carries its own TLS requirement.
        if self.editing_id.is_none() && self.template.cloud_preset.is_empty() {
            self.template.ssl_mode = default_ssl_mode(driver);
        }
        if let Some(port_field) = self.fields.iter().find(|field| field.key == FieldKey::Port) {
            if let FieldState::Single(state) = &port_field.state {
                let current = state.read(cx).value().trim().to_owned();
                if current.is_empty() || is_known_default_port(&current) {
                    let next_port = default_port_for_driver(driver).to_owned();
                    state.update(cx, |input, cx| input.set_value(next_port, window, cx));
                }
            }
        }
        self.test_valid = false;
        self.tested_draft = None;
        self.error = None;
    }

    /// Moves the catalog's keyboard cursor by `delta` rows, clamped to `len` (the
    /// current filtered driver count). Clamping here, rather than resetting on
    /// every keystroke, keeps the cursor valid after the list is narrowed.
    pub(crate) fn move_catalog_cursor(&mut self, delta: isize, len: usize) {
        self.catalog_cursor = clamp_catalog_cursor(self.catalog_cursor, delta, len);
    }

    pub(crate) fn apply_uri_input<T: 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> Result<(), String> {
        let raw = self.uri_input.read(cx).value().trim().to_owned();
        let parsed = parse_connection_uri(&raw).inspect_err(|err| {
            self.uri_error = Some(err.clone());
        })?;
        self.template.driver = parsed.driver;
        if let Some(ssl) = parsed.ssl_mode {
            self.template.ssl_mode = ssl;
        }
        self.write_single_field(FieldKey::Host, parsed.host, window, cx);
        self.write_single_field(FieldKey::Port, parsed.port, window, cx);
        self.write_single_field(FieldKey::Database, parsed.database, window, cx);
        self.write_single_field(FieldKey::Username, parsed.username, window, cx);
        if let Some(password) = parsed.password {
            self.write_single_field(FieldKey::Password, password, window, cx);
        }
        self.uri_error = None;
        self.error = None;
        self.test_valid = false;
        self.tested_draft = None;
        Ok(())
    }

    fn write_single_field<T: 'static>(&self, key: FieldKey, value: String, window: &mut Window, cx: &mut Context<T>) {
        let Some(field) = self.fields.iter().find(|field| field.key == key) else {
            return;
        };
        if let FieldState::Single(state) = &field.state {
            state.update(cx, |input, cx| input.set_value(value, window, cx));
        }
    }
}

fn driver_category_changed(previous: UiDriver, next: UiDriver) -> bool {
    let is_file_based = |driver| matches!(driver, UiDriver::Sqlite | UiDriver::DuckDb);
    is_file_based(previous) != is_file_based(next)
}

fn build_field_inputs<T: 'static>(
    draft: &UiConnectionDraft,
    editing: bool,
    window: &mut Window,
    cx: &mut Context<T>,
) -> Vec<FieldInput> {
    FieldKey::ALL
        .into_iter()
        .map(|key| {
            let value = key.read(draft);
            let state = if key.multiline() {
                FieldState::Multi(cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .rows(3)
                        .placeholder(key.placeholder(editing))
                        .default_value(value)
                }))
            } else {
                FieldState::Single(cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(key.placeholder(editing))
                        .masked(key.secret())
                        .default_value(value)
                }))
            };
            FieldInput { key, state }
        })
        .collect()
}

fn read_saved_schema_filter(editing_id: Option<&str>, cx: &App) -> (String, String) {
    let Some(id) = editing_id else {
        return (String::new(), String::new());
    };
    let Some(settings) = cx.try_global::<AppSettings>() else {
        return (String::new(), String::new());
    };
    let Some(filter) = settings.0.sidebar_table_filters.get(id) else {
        return (String::new(), String::new());
    };
    (filter.include.join(", "), filter.exclude.join(", "))
}

pub(crate) fn apply_parsed_uri_to_draft(raw: &str, draft: &mut UiConnectionDraft) {
    match parse_connection_uri(raw) {
        Ok(parsed) => {
            draft.driver = parsed.driver;
            draft.host = parsed.host;
            draft.port = parsed.port;
            draft.database = parsed.database;
            draft.username = parsed.username;
            if let Some(pw) = parsed.password {
                draft.password = pw;
            }
            if let Some(ssl) = parsed.ssl_mode {
                draft.ssl_mode = ssl;
            }
        }
        Err(_) => {
            draft.host.clear();
            draft.port.clear();
            draft.database.clear();
            draft.username.clear();
        }
    }
}

pub(crate) fn format_connection_url_preview(draft: &UiConnectionDraft) -> String {
    let db = draft.database.trim();
    match draft.driver {
        UiDriver::Sqlite => {
            if db.is_empty() {
                "sqlite:///path/to/database.db".to_owned()
            } else {
                format!("sqlite://{db}")
            }
        }
        UiDriver::DuckDb => {
            if db.is_empty() {
                "duckdb:///path/to/database.duckdb".to_owned()
            } else {
                format!("duckdb://{db}")
            }
        }
        UiDriver::MongoDb => {
            if draft.mongo_uri.trim().is_empty() {
                "mongodb://localhost:27017/".to_owned()
            } else {
                draft.mongo_uri.trim().to_owned()
            }
        }
        driver => {
            let scheme = match driver {
                UiDriver::Postgres => "postgresql",
                UiDriver::Mysql => "mysql",
                UiDriver::SqlServer => "sqlserver",
                UiDriver::Oracle => "oracle",
                UiDriver::Sqlite | UiDriver::MongoDb | UiDriver::DuckDb => unreachable!(),
            };
            let host = if draft.host.trim().is_empty() {
                "localhost"
            } else {
                draft.host.trim()
            };
            let port = if draft.port.trim().is_empty() {
                default_port_for_driver(driver)
            } else {
                draft.port.trim()
            };
            let user_part = if draft.username.trim().is_empty() {
                String::new()
            } else {
                format!("{}@", draft.username.trim())
            };
            let port_part = if port.is_empty() {
                String::new()
            } else {
                format!(":{port}")
            };
            format!("{scheme}://{user_part}{host}{port_part}/{db}")
        }
    }
}

/// Drops pasted spaces and settings the driver rejects. The password is left untouched.
fn normalize_draft(draft: &mut UiConnectionDraft) {
    for value in [
        &mut draft.host,
        &mut draft.port,
        &mut draft.database,
        &mut draft.username,
    ] {
        if value.trim().len() != value.len() {
            *value = value.trim().to_owned();
        }
    }
    // The option is hidden for Oracle, so an earlier saved value must not keep blocking it.
    if draft.driver == UiDriver::Oracle {
        draft.readonly = false;
    }
}

/// TLS is opt-in: most servers here are local or plain TCP. MySQL keeps it because without TLS
/// its default authentication needs RSA support, which this build leaves out.
pub(crate) fn default_ssl_mode(driver: UiDriver) -> UiSslMode {
    match driver {
        UiDriver::Mysql => UiSslMode::Require,
        _ => UiSslMode::Disable,
    }
}

pub(crate) fn default_port_for_driver(driver: UiDriver) -> &'static str {
    match driver {
        UiDriver::Postgres => "5432",
        UiDriver::Mysql => "3306",
        UiDriver::SqlServer => "1433",
        UiDriver::Oracle => "1521",
        UiDriver::Sqlite => "",
        UiDriver::MongoDb => "",
        UiDriver::DuckDb => "",
    }
}

fn is_known_default_port(port: &str) -> bool {
    matches!(port, "5432" | "3306" | "1433" | "1521")
}

/// Pure cursor arithmetic for the driver catalog's Up/Down navigation: moves
/// `current` by `delta` rows and clamps the result to `0..len`. Returns 0 when
/// the list is empty.
fn clamp_catalog_cursor(current: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let current = current.min(len - 1) as isize;
    (current + delta).clamp(0, len as isize - 1) as usize
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedUriFields {
    pub(crate) driver: UiDriver,
    pub(crate) host: String,
    pub(crate) port: String,
    pub(crate) database: String,
    pub(crate) username: String,
    pub(crate) password: Option<String>,
    pub(crate) ssl_mode: Option<UiSslMode>,
}

pub(crate) fn parse_connection_uri(raw: &str) -> Result<ParsedUriFields, String> {
    let trimmed = raw.trim();
    if let Some(path) = trimmed
        .strip_prefix("sqlite://")
        .or_else(|| trimmed.strip_prefix("sqlite3://"))
    {
        let cleaned = path.split('?').next().unwrap_or(path).trim();
        if cleaned.is_empty() {
            return Err("SQLite URI is missing a file path".to_owned());
        }
        return Ok(ParsedUriFields {
            driver: UiDriver::Sqlite,
            host: String::new(),
            port: String::new(),
            database: cleaned.to_owned(),
            username: String::new(),
            password: None,
            ssl_mode: None,
        });
    }
    let normalized = trimmed.strip_prefix("jdbc:").unwrap_or(trimmed);
    let parsed = parse_connection_snippet(normalized)?;
    Ok(ParsedUriFields {
        driver: map_driver_type(parsed.driver),
        host: parsed.host,
        port: parsed.port.to_string(),
        database: parsed.database,
        username: parsed.username,
        password: parsed.password,
        ssl_mode: parsed.ssl_mode.map(map_ssl_mode),
    })
}

fn map_driver_type(driver: DriverType) -> UiDriver {
    match driver {
        DriverType::Postgres => UiDriver::Postgres,
        DriverType::SQLite => UiDriver::Sqlite,
        DriverType::Mysql => UiDriver::Mysql,
        DriverType::SqlServer => UiDriver::SqlServer,
        DriverType::Oracle => UiDriver::Oracle,
        DriverType::MongoDb => UiDriver::MongoDb,
        DriverType::DuckDb => UiDriver::DuckDb,
    }
}

fn map_ssl_mode(mode: SslMode) -> UiSslMode {
    match mode {
        SslMode::Disable => UiSslMode::Disable,
        SslMode::Require => UiSslMode::Require,
        SslMode::VerifyCa => UiSslMode::VerifyCa,
        SslMode::VerifyFull => UiSslMode::VerifyFull,
    }
}

#[cfg(test)]
#[path = "tests/connection_editor_tests.rs"]
mod tests;
