use std::collections::BTreeMap;
use std::sync::Arc;

use db_pro_core::domain::history::Settings;
use db_pro_core::ports::SettingsRepository;
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};
use tokio::runtime::Handle;

use crate::app::i18n::{tr, UiLanguage};
use crate::app::keybindings::{reset_all, reset_one, save_override};
use crate::app::preferences::{apply_language, apply_reduce_motion, apply_theme_preference, AppSettings};

mod keybindings_view;
mod view;

const MIN_PAGE_SIZE: u32 = 25;
const MAX_PAGE_SIZE: u32 = 1000;
const MIN_FONT_SIZE: f32 = 10.0;
const MAX_FONT_SIZE: f32 = 24.0;
const MIN_TAB_WIDTH: u8 = 2;
const MAX_TAB_WIDTH: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::settings) enum SettingsSection {
    #[default]
    General,
    Appearance,
    Editor,
    DataGrid,
    Keybindings,
    Language,
}

impl SettingsSection {
    pub(in crate::settings) const ALL: [Self; 6] = [
        Self::General,
        Self::Appearance,
        Self::Editor,
        Self::DataGrid,
        Self::Keybindings,
        Self::Language,
    ];

    pub(in crate::settings) fn icon(self) -> gpui_kit::assets::IconName {
        use gpui_kit::assets::IconName;
        match self {
            Self::General => IconName::SlidersHorizontal,
            Self::Appearance => IconName::Palette,
            Self::Editor => IconName::Code,
            Self::DataGrid => IconName::Table,
            Self::Keybindings => IconName::Keyboard,
            Self::Language => IconName::Globe,
        }
    }

    pub(in crate::settings) fn label(self) -> String {
        match self {
            Self::General => tr("settings.section_general"),
            Self::Appearance => tr("gpui.section_appearance_motion"),
            Self::Editor => tr("settings.section_editor"),
            Self::DataGrid => tr("settings.section_data_grid"),
            Self::Keybindings => tr("settings.section_keybindings"),
            Self::Language => tr("gpui.section_language"),
        }
    }
}

enum SettingsUpdate {
    Theme { theme: String },
    ReduceMotion { reduce_motion: bool },
    DefaultConnection { connection_id: Option<String> },
    RestoreTabs { restore: bool },
    ConfirmDestructive { confirm: bool },
    Editor { font_size: f32, tab_width: u8 },
    PageSize { page_size: u32 },
    Language { language: String },
    Keybindings { overrides: BTreeMap<String, String> },
}

impl SettingsUpdate {
    fn apply(self, settings: &mut Settings) {
        match self {
            Self::Theme { theme } => {
                settings.theme = theme;
            }
            Self::ReduceMotion { reduce_motion } => settings.reduce_motion = reduce_motion,
            Self::DefaultConnection { connection_id } => settings.default_connection_id = connection_id,
            Self::RestoreTabs { restore } => settings.restore_tabs_on_startup = restore,
            Self::ConfirmDestructive { confirm } => settings.confirm_destructive_queries = confirm,
            Self::Editor { font_size, tab_width } => {
                settings.editor_font_size = font_size;
                settings.tab_width = tab_width;
            }
            Self::PageSize { page_size } => settings.page_size = page_size,
            Self::Language { language } => settings.language = language,
            Self::Keybindings { overrides } => settings.keybindings = overrides,
        }
    }
}

pub(crate) struct SettingsPanel {
    pub(in crate::settings) connection: Option<UiConnectionSummary>,
    store: Arc<dyn SettingsRepository>,
    runtime_handle: Handle,
    pub(in crate::settings) section: SettingsSection,
    pub(in crate::settings) settings: Option<Settings>,
    pub(in crate::settings) page_size_input: Option<Entity<InputState>>,
    pub(in crate::settings) font_size_input: Option<Entity<InputState>>,
    pub(in crate::settings) tab_width_input: Option<Entity<InputState>>,
    pub(in crate::settings) keybindings_search_input: Option<Entity<InputState>>,
    pub(in crate::settings) keybinding_edit_id: Option<String>,
    pub(in crate::settings) keybinding_edit_input: Option<Entity<InputState>>,
    input_subscriptions: Vec<Subscription>,
    load_started: bool,
    pub(in crate::settings) loading: bool,
    pub(in crate::settings) saving: bool,
    pub(in crate::settings) notice: Option<String>,
    pub(in crate::settings) error: Option<String>,
}

impl SettingsPanel {
    pub(crate) fn new(
        connection: UiConnectionSummary,
        store: Arc<dyn SettingsRepository>,
        runtime_handle: Handle,
    ) -> Self {
        Self::with_connection(Some(connection), store, runtime_handle)
    }

    pub(crate) fn new_standalone(store: Arc<dyn SettingsRepository>, runtime_handle: Handle) -> Self {
        Self::with_connection(None, store, runtime_handle)
    }

    fn with_connection(
        connection: Option<UiConnectionSummary>,
        store: Arc<dyn SettingsRepository>,
        runtime_handle: Handle,
    ) -> Self {
        Self {
            connection,
            store,
            runtime_handle,
            section: SettingsSection::General,
            settings: None,
            page_size_input: None,
            font_size_input: None,
            tab_width_input: None,
            keybindings_search_input: None,
            keybinding_edit_id: None,
            keybinding_edit_input: None,
            input_subscriptions: Vec::new(),
            load_started: false,
            loading: false,
            saving: false,
            notice: None,
            error: None,
        }
    }

    pub(crate) fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.load_started {
            return;
        }
        self.load_started = true;
        self.loading = true;
        self.error = None;
        self.notice = None;

        let store = Arc::clone(&self.store);
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.runtime_handle.spawn(async move {
            let result = store.load().await.map_err(|error| error.to_string());
            let _ = sender.send(result);
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("Settings load worker stopped before replying".to_owned()));
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(mut settings) => {
                        normalize_settings(&mut settings);
                        this.settings = Some(settings);
                        this.error = None;
                    }
                    Err(error) => {
                        this.error = Some(format!("Could not load settings: {error}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(in crate::settings) fn reset_load_state(&mut self) {
        self.load_started = false;
        self.loading = false;
        self.page_size_input = None;
        self.font_size_input = None;
        self.tab_width_input = None;
        self.keybindings_search_input = None;
        self.keybinding_edit_id = None;
        self.keybinding_edit_input = None;
        self.input_subscriptions.clear();
        self.notice = None;
        self.error = None;
    }

    pub(in crate::settings) fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = self.settings.clone() else {
            return;
        };
        if self.page_size_input.is_none() {
            let state = self.spawn_input(&settings.page_size.to_string(), "Rows per page", window, cx);
            self.page_size_input = Some(state);
        }
        if self.font_size_input.is_none() {
            let state = self.spawn_input(&format!("{}", settings.editor_font_size), "14", window, cx);
            self.font_size_input = Some(state);
        }
        if self.tab_width_input.is_none() {
            let state = self.spawn_input(&settings.tab_width.to_string(), "2", window, cx);
            self.tab_width_input = Some(state);
        }
        if self.keybindings_search_input.is_none() {
            let state = self.spawn_input("", &tr("gpui.keybindings_search"), window, cx);
            self.keybindings_search_input = Some(state);
        }
    }

    fn spawn_input(
        &mut self,
        initial: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let initial = initial.to_owned();
        let placeholder = placeholder.to_owned();
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(initial)
        });
        let subscription = cx.subscribe(&state, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.input_subscriptions.push(subscription);
        state
    }

    pub(in crate::settings) fn set_theme_mode(&mut self, theme: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        apply_theme_preference(theme, Some(window), cx);
        self.save_settings(
            SettingsUpdate::Theme {
                theme: theme.to_owned(),
            },
            "Appearance settings saved",
            cx,
        );
    }

    pub(in crate::settings) fn set_reduce_motion(&mut self, reduce_motion: bool, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        apply_reduce_motion(reduce_motion, cx);
        self.save_settings(
            SettingsUpdate::ReduceMotion { reduce_motion },
            "Motion preference saved",
            cx,
        );
    }

    pub(in crate::settings) fn set_restore_tabs(&mut self, restore: bool, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        self.save_settings(SettingsUpdate::RestoreTabs { restore }, "Startup settings saved", cx);
    }

    pub(in crate::settings) fn set_confirm_destructive(&mut self, confirm: bool, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        self.save_settings(
            SettingsUpdate::ConfirmDestructive { confirm },
            "Query safety settings saved",
            cx,
        );
    }

    pub(in crate::settings) fn toggle_default_connection(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        let Some(connection) = &self.connection else {
            return;
        };
        let is_default = self
            .settings
            .as_ref()
            .and_then(|settings| settings.default_connection_id.as_deref())
            == Some(connection.id.as_str());
        let (connection_id, notice) = if is_default {
            (None, "Startup default connection cleared")
        } else {
            (Some(connection.id.clone()), "Startup default connection saved")
        };
        self.save_settings(SettingsUpdate::DefaultConnection { connection_id }, notice, cx);
    }

    pub(in crate::settings) fn save_editor_settings(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        let Some(font_input) = self.font_size_input.clone() else {
            return;
        };
        let Some(tab_input) = self.tab_width_input.clone() else {
            return;
        };
        let font_raw = font_input.read(cx).value().trim().to_owned();
        let tab_raw = tab_input.read(cx).value().trim().to_owned();
        let Ok(font_size) = font_raw.parse::<f32>() else {
            self.fail_validation(
                format!("Editor font size must be between {MIN_FONT_SIZE} and {MAX_FONT_SIZE} px."),
                cx,
            );
            return;
        };
        if !font_size.is_finite() || !(MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&font_size) {
            self.fail_validation(
                format!("Editor font size must be between {MIN_FONT_SIZE} and {MAX_FONT_SIZE} px."),
                cx,
            );
            return;
        }
        let Ok(tab_width) = tab_raw.parse::<u8>() else {
            self.fail_validation(
                format!("Tab width must be from {MIN_TAB_WIDTH} to {MAX_TAB_WIDTH} spaces."),
                cx,
            );
            return;
        };
        if !(MIN_TAB_WIDTH..=MAX_TAB_WIDTH).contains(&tab_width) {
            self.fail_validation(
                format!("Tab width must be from {MIN_TAB_WIDTH} to {MAX_TAB_WIDTH} spaces."),
                cx,
            );
            return;
        }
        self.save_settings(
            SettingsUpdate::Editor { font_size, tab_width },
            "Editor settings saved",
            cx,
        );
    }

    pub(in crate::settings) fn save_page_size(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        let Some(input) = self.page_size_input.clone() else {
            return;
        };
        let raw = input.read(cx).value().trim().to_owned();
        let page_size = match raw.parse::<u32>() {
            Ok(value) if (MIN_PAGE_SIZE..=MAX_PAGE_SIZE).contains(&value) => value,
            _ => {
                self.fail_validation(
                    format!("Rows per page must be a whole number from {MIN_PAGE_SIZE} to {MAX_PAGE_SIZE}."),
                    cx,
                );
                return;
            }
        };
        self.save_settings(SettingsUpdate::PageSize { page_size }, "Data grid settings saved", cx);
    }

    pub(in crate::settings) fn set_language(&mut self, language: UiLanguage, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        language.apply();
        self.save_settings(
            SettingsUpdate::Language {
                language: language.code().to_owned(),
            },
            "Language settings saved",
            cx,
        );
    }

    pub(in crate::settings) fn apply_editor_preset(
        &mut self,
        font_size: f32,
        tab_width: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading || self.saving {
            return;
        }
        if let Some(input) = &self.font_size_input {
            input.update(cx, |state, cx| state.set_value(format!("{font_size}"), window, cx));
        }
        if let Some(input) = &self.tab_width_input {
            input.update(cx, |state, cx| state.set_value(tab_width.to_string(), window, cx));
        }
        self.save_settings(
            SettingsUpdate::Editor { font_size, tab_width },
            "Editor settings saved",
            cx,
        );
    }

    pub(in crate::settings) fn apply_page_size_preset(
        &mut self,
        page_size: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loading || self.saving {
            return;
        }
        if let Some(input) = &self.page_size_input {
            input.update(cx, |state, cx| state.set_value(page_size.to_string(), window, cx));
        }
        self.save_settings(SettingsUpdate::PageSize { page_size }, "Data grid settings saved", cx);
    }

    pub(in crate::settings) fn begin_edit_keybinding(
        &mut self,
        command_id: &str,
        current_chord: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keybinding_edit_id = Some(command_id.to_owned());
        self.keybinding_edit_input =
            Some(self.spawn_input(current_chord, &tr("gpui.keybindings_record_hint"), window, cx));
        self.error = None;
        cx.notify();
    }

    pub(in crate::settings) fn record_keybinding_chord(
        &mut self,
        chord: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(input) = &self.keybinding_edit_input {
            input.update(cx, |state, cx| state.set_value(chord, window, cx));
            cx.notify();
        }
    }

    pub(in crate::settings) fn cancel_edit_keybinding(&mut self, cx: &mut Context<Self>) {
        self.keybinding_edit_id = None;
        self.keybinding_edit_input = None;
        self.error = None;
        cx.notify();
    }

    pub(in crate::settings) fn commit_keybinding_edit(&mut self, command_id: &str, cx: &mut Context<Self>) {
        let Some(input) = self.keybinding_edit_input.clone() else {
            return;
        };
        let draft = input.read(cx).value().to_string();
        let mut overrides = self
            .settings
            .as_ref()
            .map(|s| s.keybindings.clone())
            .unwrap_or_default();
        if let Err(err) = save_override(&mut overrides, command_id, &draft) {
            self.fail_validation(err, cx);
            return;
        }
        self.keybinding_edit_id = None;
        self.keybinding_edit_input = None;
        self.save_settings(SettingsUpdate::Keybindings { overrides }, "Keybinding saved", cx);
    }

    pub(in crate::settings) fn reset_keybinding(&mut self, command_id: &str, cx: &mut Context<Self>) {
        let mut overrides = self
            .settings
            .as_ref()
            .map(|s| s.keybindings.clone())
            .unwrap_or_default();
        if reset_one(&mut overrides, command_id) {
            self.save_settings(
                SettingsUpdate::Keybindings { overrides },
                "Keybinding reset to default",
                cx,
            );
        }
    }

    pub(in crate::settings) fn reset_all_keybindings(&mut self, cx: &mut Context<Self>) {
        let mut overrides = self
            .settings
            .as_ref()
            .map(|s| s.keybindings.clone())
            .unwrap_or_default();
        if reset_all(&mut overrides) {
            self.keybinding_edit_id = None;
            self.keybinding_edit_input = None;
            self.save_settings(
                SettingsUpdate::Keybindings { overrides },
                "All keybindings reset to defaults",
                cx,
            );
        }
    }

    fn fail_validation(&mut self, message: String, cx: &mut Context<Self>) {
        self.error = Some(message);
        self.notice = None;
        cx.notify();
    }

    fn save_settings(&mut self, update: SettingsUpdate, success_notice: &'static str, cx: &mut Context<Self>) {
        self.saving = true;
        self.error = None;
        self.notice = None;

        let store = Arc::clone(&self.store);
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.runtime_handle.spawn(async move {
            let result = match store.load().await {
                Ok(mut settings) => {
                    update.apply(&mut settings);
                    match store.save(&settings).await {
                        Ok(()) => Ok(settings),
                        Err(error) => Err(error.to_string()),
                    }
                }
                Err(error) => Err(error.to_string()),
            };
            let _ = sender.send(result);
        });
        cx.spawn(async move |this, cx| {
            let result = receiver
                .await
                .unwrap_or_else(|_| Err("Settings save worker stopped before replying".to_owned()));
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(mut settings) => {
                        normalize_settings(&mut settings);
                        apply_language(&settings);
                        apply_reduce_motion(settings.reduce_motion, cx);
                        cx.set_global(AppSettings(settings.clone()));
                        this.settings = Some(settings);
                        this.notice = Some(success_notice.to_owned());
                    }
                    Err(error) => {
                        this.error = Some(format!("Could not save settings: {error}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

fn normalize_settings(settings: &mut Settings) {
    settings.page_size = settings.page_size.clamp(MIN_PAGE_SIZE, MAX_PAGE_SIZE);
    settings.editor_font_size = settings.editor_font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    settings.tab_width = settings.tab_width.clamp(MIN_TAB_WIDTH, MAX_TAB_WIDTH);
}
