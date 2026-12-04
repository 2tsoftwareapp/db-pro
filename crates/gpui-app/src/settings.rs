use std::sync::Arc;

use db_pro_core::domain::history::Settings;
use db_pro_core::ports::SettingsRepository;
use db_pro_protocol::UiConnectionSummary;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{AppContext as _, Context, Entity, Subscription, Window};
use tokio::runtime::Handle;

mod view;

const MIN_PAGE_SIZE: u32 = 25;
const MAX_PAGE_SIZE: u32 = 1000;

enum SettingsUpdate {
    Theme { dark_mode: bool },
    DefaultConnection { connection_id: Option<String> },
    PageSize { page_size: u32 },
}

impl SettingsUpdate {
    fn apply(self, settings: &mut Settings) {
        match self {
            Self::Theme { dark_mode } => {
                settings.theme = if dark_mode { "dark" } else { "light" }.to_owned();
            }
            Self::DefaultConnection { connection_id } => {
                settings.default_connection_id = connection_id;
            }
            Self::PageSize { page_size } => {
                settings.page_size = page_size;
            }
        }
    }
}

pub(crate) struct SettingsPanel {
    pub(in crate::settings) connection: UiConnectionSummary,
    store: Arc<dyn SettingsRepository>,
    runtime_handle: Handle,
    pub(in crate::settings) settings: Option<Settings>,
    pub(in crate::settings) page_size_input: Option<Entity<InputState>>,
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
        Self {
            connection,
            store,
            runtime_handle,
            settings: None,
            page_size_input: None,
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
                        settings.page_size = settings.page_size.clamp(MIN_PAGE_SIZE, MAX_PAGE_SIZE);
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
        self.input_subscriptions.clear();
        self.notice = None;
        self.error = None;
    }

    pub(in crate::settings) fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.is_none() || self.page_size_input.is_some() {
            return;
        }
        let page_size = self
            .settings
            .as_ref()
            .map(|settings| settings.page_size)
            .unwrap_or_default()
            .to_string();
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Rows per page")
                .default_value(page_size)
        });
        let subscription = cx.subscribe(&state, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        self.page_size_input = Some(state);
        self.input_subscriptions.push(subscription);
    }

    pub(in crate::settings) fn set_dark_mode(&mut self, dark_mode: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        let mode = if dark_mode { ThemeMode::Dark } else { ThemeMode::Light };
        Theme::change(mode, Some(window), cx);
        self.save_settings(SettingsUpdate::Theme { dark_mode }, "Appearance settings saved", cx);
    }

    pub(in crate::settings) fn toggle_default_connection(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.saving {
            return;
        }
        let is_default = self
            .settings
            .as_ref()
            .and_then(|settings| settings.default_connection_id.as_deref())
            == Some(self.connection.id.as_str());
        let (connection_id, notice) = if is_default {
            (None, "Startup default connection cleared")
        } else {
            (Some(self.connection.id.clone()), "Startup default connection saved")
        };
        self.save_settings(SettingsUpdate::DefaultConnection { connection_id }, notice, cx);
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
                self.error = Some(format!(
                    "Rows per page must be a whole number from {MIN_PAGE_SIZE} to {MAX_PAGE_SIZE}."
                ));
                self.notice = None;
                cx.notify();
                return;
            }
        };
        self.save_settings(SettingsUpdate::PageSize { page_size }, "Data grid settings saved", cx);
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
                    Ok(settings) => {
                        cx.set_global(crate::app::preferences::AppSettings(settings.clone()));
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
