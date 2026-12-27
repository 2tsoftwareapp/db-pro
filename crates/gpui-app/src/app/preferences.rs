//! Persisted app settings that change how the shell behaves.

use std::sync::Arc;

use db_pro_core::domain::history::Settings;
use db_pro_core::ports::SettingsRepository;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, BorrowAppContext as _, Context, Global, Window};
use tokio::runtime::Handle;

use super::MigrationShell;

/// Last settings read from or written to the store.
pub(crate) struct AppSettings(pub(crate) Settings);

impl Global for AppSettings {}

pub(crate) fn page_size(cx: &App) -> u64 {
    cx.try_global::<AppSettings>()
        .map_or_else(|| Settings::default().page_size, |settings| settings.0.page_size)
        .clamp(25, 1000)
        .into()
}

/// `None` when idle connections are never closed.
pub(crate) fn idle_disconnect_after(cx: &App) -> Option<std::time::Duration> {
    let minutes = cx.try_global::<AppSettings>().map_or_else(
        || Settings::default().idle_disconnect_minutes,
        |settings| settings.0.idle_disconnect_minutes,
    );
    (minutes > 0).then(|| std::time::Duration::from_secs(u64::from(minutes) * 60))
}

/// `None` when result rows have no memory limit.
pub(crate) fn result_memory_budget(cx: &App) -> Option<usize> {
    let megabytes = cx.try_global::<AppSettings>().map_or_else(
        || Settings::default().result_memory_mb,
        |settings| settings.0.result_memory_mb,
    );
    (megabytes > 0).then(|| (megabytes as usize).saturating_mul(1024 * 1024))
}

/// `DB_PRO_GPUI_THEME` overrides the stored theme for captures and tests.
pub(super) fn apply_theme(settings: &Settings, cx: &mut App) {
    super::theme::install_brand_themes(settings, cx);
}

pub(crate) fn apply_language(settings: &Settings) {
    super::i18n::apply_language_code(&settings.language);
}

pub(crate) fn apply_reduce_motion(reduce_motion: bool, cx: &mut App) {
    super::theme::apply_reduce_motion(reduce_motion, cx);
}

pub(crate) fn apply_theme_preference(theme_name: &str, window: Option<&mut Window>, cx: &mut App) {
    super::theme::apply_theme_preference(theme_name, window, cx);
}

pub(crate) fn current_ui_zoom(cx: &App) -> f32 {
    cx.try_global::<AppSettings>()
        .map_or(super::theme::DEFAULT_UI_ZOOM, |settings| {
            super::theme::sanitize_ui_zoom(settings.0.ui_zoom)
        })
}

pub(crate) fn apply_ui_zoom(zoom: f32, window: Option<&mut Window>, cx: &mut App) -> f32 {
    super::theme::apply_ui_zoom(zoom, window, cx)
}

#[derive(Clone)]
pub(super) struct SettingsStore {
    pub(super) repository: Arc<dyn SettingsRepository>,
    pub(super) handle: Handle,
}

pub(super) fn pinned_default_connection_id(cx: &App) -> Option<String> {
    cx.try_global::<AppSettings>()
        .and_then(|settings| settings.0.default_connection_id.clone())
}

impl MigrationShell {
    pub(super) fn toggle_pinned_default_connection(&mut self, connection_id: String, cx: &mut Context<Self>) {
        let next = if pinned_default_connection_id(cx).as_deref() == Some(connection_id.as_str()) {
            None
        } else {
            Some(connection_id)
        };
        if cx.try_global::<AppSettings>().is_some() {
            cx.update_global::<AppSettings, _>(|settings, _| {
                settings.0.default_connection_id = next.clone();
            });
        }
        if let Some(store) = self.settings_store.clone() {
            store.handle.spawn(async move {
                let result = match store.repository.load().await {
                    Ok(mut settings) => {
                        settings.default_connection_id = next;
                        store.repository.save(&settings).await
                    }
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    tracing::warn!(%error, "could not save startup default connection");
                }
            });
        }
        if let Some(panel) = &self.hub_settings {
            panel.update(cx, |panel, cx| panel.reload(cx));
        }
        cx.notify();
    }

    pub(super) fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (mode, name) = if gpui_kit::component::ActiveTheme::theme(&**cx).is_dark() {
            (ThemeMode::Light, "light")
        } else {
            (ThemeMode::Dark, "dark")
        };
        Theme::change(mode, Some(window), cx);
        let zoom = current_ui_zoom(cx);
        apply_ui_zoom(zoom, Some(window), cx);
        if cx.try_global::<AppSettings>().is_some() {
            cx.update_global::<AppSettings, _>(|settings, _| settings.0.theme = name.to_owned());
        }
        if let Some(store) = self.settings_store.clone() {
            store.handle.spawn(async move {
                let result = match store.repository.load().await {
                    Ok(mut settings) => {
                        settings.theme = name.to_owned();
                        store.repository.save(&settings).await
                    }
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    tracing::warn!(%error, "could not save the theme");
                }
            });
        }
        cx.notify();
    }

    pub(super) fn zoom_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = super::theme::step_ui_zoom(current_ui_zoom(cx), super::theme::UI_ZOOM_STEP);
        self.set_ui_zoom(next, window, cx);
    }

    pub(super) fn zoom_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = super::theme::step_ui_zoom(current_ui_zoom(cx), -super::theme::UI_ZOOM_STEP);
        self.set_ui_zoom(next, window, cx);
    }

    pub(super) fn reset_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_ui_zoom(super::theme::DEFAULT_UI_ZOOM, window, cx);
    }

    fn set_ui_zoom(&mut self, zoom: f32, window: &mut Window, cx: &mut Context<Self>) {
        let next = apply_ui_zoom(zoom, Some(window), cx);
        if cx.try_global::<AppSettings>().is_some() {
            cx.update_global::<AppSettings, _>(|settings, _| settings.0.ui_zoom = next);
        }
        if let Some(store) = self.settings_store.clone() {
            store.handle.spawn(async move {
                let result = match store.repository.load().await {
                    Ok(mut settings) => {
                        settings.ui_zoom = next;
                        store.repository.save(&settings).await
                    }
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    tracing::warn!(%error, "could not save UI zoom");
                }
            });
        }
        cx.notify();
    }

    pub(super) fn save_pinned_tables(&mut self, connection_id: String, tables: Vec<String>, cx: &mut Context<Self>) {
        if cx.try_global::<AppSettings>().is_some() {
            cx.update_global::<AppSettings, _>(|settings, _| {
                if tables.is_empty() {
                    settings.0.pinned_tables.remove(&connection_id);
                } else {
                    settings.0.pinned_tables.insert(connection_id.clone(), tables.clone());
                }
            });
        }
        if let Some(store) = self.settings_store.clone() {
            store.handle.spawn(async move {
                let result = match store.repository.load().await {
                    Ok(mut settings) => {
                        if tables.is_empty() {
                            settings.pinned_tables.remove(&connection_id);
                        } else {
                            settings.pinned_tables.insert(connection_id, tables);
                        }
                        store.repository.save(&settings).await
                    }
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    tracing::warn!(%error, "could not save pinned sidebar tables");
                }
            });
        }
    }

    pub(super) fn save_table_filters(
        &mut self,
        connection_id: String,
        filter: db_pro_core::domain::history::SidebarTableNameFilter,
        cx: &mut Context<Self>,
    ) {
        if cx.try_global::<AppSettings>().is_some() {
            cx.update_global::<AppSettings, _>(|settings, _| {
                if filter.is_empty() {
                    settings.0.sidebar_table_filters.remove(&connection_id);
                } else {
                    settings
                        .0
                        .sidebar_table_filters
                        .insert(connection_id.clone(), filter.clone());
                }
            });
        }
        if let Some(store) = self.settings_store.clone() {
            store.handle.spawn(async move {
                let result = match store.repository.load().await {
                    Ok(mut settings) => {
                        if filter.is_empty() {
                            settings.sidebar_table_filters.remove(&connection_id);
                        } else {
                            settings.sidebar_table_filters.insert(connection_id, filter);
                        }
                        store.repository.save(&settings).await
                    }
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    tracing::warn!(%error, "could not save sidebar table filters");
                }
            });
        }
    }

    pub(super) fn save_virtual_groups(
        &mut self,
        connection_id: String,
        config: db_pro_core::domain::history::SidebarVirtualGroupConfig,
        cx: &mut Context<Self>,
    ) {
        if cx.try_global::<AppSettings>().is_some() {
            cx.update_global::<AppSettings, _>(|settings, _| {
                if config.is_empty() {
                    settings.0.sidebar_virtual_groups.remove(&connection_id);
                } else {
                    settings
                        .0
                        .sidebar_virtual_groups
                        .insert(connection_id.clone(), config.clone());
                }
            });
        }
        if let Some(store) = self.settings_store.clone() {
            store.handle.spawn(async move {
                let result = match store.repository.load().await {
                    Ok(mut settings) => {
                        if config.is_empty() {
                            settings.sidebar_virtual_groups.remove(&connection_id);
                        } else {
                            settings.sidebar_virtual_groups.insert(connection_id, config);
                        }
                        store.repository.save(&settings).await
                    }
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    tracing::warn!(%error, "could not save sidebar virtual groups");
                }
            });
        }
    }

    pub(super) fn save_sidebar_preferences(
        &mut self,
        prefs: db_pro_core::domain::history::SidebarPreferences,
        cx: &mut Context<Self>,
    ) {
        if cx.try_global::<AppSettings>().is_some() {
            cx.update_global::<AppSettings, _>(|settings, _| {
                settings.0.sidebar_preferences = prefs.clone();
            });
        }
        if let Some(store) = self.settings_store.clone() {
            store.handle.spawn(async move {
                let result = match store.repository.load().await {
                    Ok(mut settings) => {
                        settings.sidebar_preferences = prefs;
                        store.repository.save(&settings).await
                    }
                    Err(error) => Err(error),
                };
                if let Err(error) = result {
                    tracing::warn!(%error, "could not save sidebar preferences");
                }
            });
        }
    }
}
