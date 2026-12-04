use db_pro_protocol::UiConnectionDraft;
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{App, AppContext as _, Context, Entity, Window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldKey {
    Name,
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
    pub(crate) const ALL: [Self; 19] = [
        Self::Name,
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
            Self::Name => "Connection name",
            Self::Host => "Host",
            Self::Port => "Port",
            Self::Database => "Database or file path",
            Self::Username => "Username",
            Self::Password => "Password or token",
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

    pub(crate) fn placeholder(self) -> &'static str {
        match self {
            Self::Name => "Production analytics",
            Self::Host => "db.example.com",
            Self::Port => "5432",
            Self::Database => "/path/to/database.db or database name",
            Self::Username => "Database user",
            Self::Password => "Stored securely by the operating system",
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
            Self::Host => draft.host.clone(),
            Self::Port => draft.port.clone(),
            Self::Database => draft.database.clone(),
            Self::Username => draft.username.clone(),
            Self::Password => draft.password.clone(),
            Self::Group => draft.group.clone(),
            Self::Tags => draft.tags.clone(),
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

#[derive(Clone)]
pub(crate) struct ConnectionEditor {
    pub(crate) template: UiConnectionDraft,
    pub(crate) fields: Vec<FieldInput>,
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
        let fields = FieldKey::ALL
            .into_iter()
            .map(|key| {
                let value = key.read(&draft);
                let state = if key.multiline() {
                    FieldState::Multi(cx.new(|cx| {
                        TextareaState::new(window, cx)
                            .rows(3)
                            .placeholder(key.placeholder())
                            .default_value(value)
                    }))
                } else {
                    FieldState::Single(cx.new(|cx| {
                        InputState::new(window, cx)
                            .placeholder(key.placeholder())
                            .masked(key.secret())
                            .default_value(value)
                    }))
                };
                FieldInput { key, state }
            })
            .collect();
        Self {
            template: draft.clone(),
            fields,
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
        draft
    }

    pub(crate) fn is_dirty(&self, cx: &App) -> bool {
        self.draft(cx) != self.baseline
    }

    pub(crate) fn set_tested(&mut self, draft: UiConnectionDraft, valid: bool) {
        self.tested_draft = valid.then_some(draft);
        self.test_valid = valid;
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
                FieldState::Single(state) => state.update(cx, |state, cx| state.set_value(value, window, cx)),
                FieldState::Multi(state) => state.update(cx, |state, cx| state.set_value(value, window, cx)),
            }
        }
        self.template = draft.clone();
        self.baseline = draft;
        self.editing_id = editing_id;
        self.error = None;
        self.test_valid = false;
        self.tested_draft = None;
    }
}
