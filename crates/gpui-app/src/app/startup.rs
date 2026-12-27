//! Process startup: runtime, settings, window.

use std::error::Error;

use db_pro_protocol::TaskBridge;
use db_pro_runtime::{resolve_data_dir, spawn_worker, DbProRuntime};
use db_pro_ui_adapter::{spawn_command_pump, spawn_event_pump};
use gpui_kit::component::TitleBar;
use gpui_kit::*;
use tokio::runtime::{Builder, Runtime};

use super::{capture, preferences, MigrationShell};

pub(crate) fn run() -> Result<(), Box<dyn Error>> {
    let data_dir = resolve_data_dir();
    // Held for the process lifetime: dropping it early would stop flushing buffered logs.
    let _logging_guard = init_tracing(&data_dir);
    db_pro_runtime::install_crash_reporter(data_dir.clone(), env!("CARGO_PKG_VERSION"));
    // Local cargo binaries must not poke the OS keyring — every launch was prompting
    // Keychain / Credential Manager. Packaged installs keep the default (keyring on).
    configure_dev_secret_store();
    let runtime = Builder::new_multi_thread().enable_all().build()?;
    let db_runtime = match runtime.block_on(DbProRuntime::new(data_dir.clone())) {
        Ok(db_runtime) => db_runtime,
        Err(error) => {
            // Logged first: a failing restore would otherwise replace this error with its own.
            tracing::error!(%error, "DB Pro could not start");
            if !super::meta_restore::offer_restore(&data_dir)? {
                return Err(error.into());
            }
            runtime.block_on(DbProRuntime::new(data_dir.clone()))?
        }
    };
    import_legacy_layouts(&runtime, &db_runtime);

    let capture_config = capture::CaptureConfig::from_env();
    let capture_sample_id = prepare_capture_sample(&runtime, &db_runtime, capture_config.as_ref());

    let settings_store = preferences::SettingsStore {
        repository: db_runtime.meta_store(),
        handle: runtime.handle().clone(),
    };
    let settings = load_settings(&runtime, &settings_store);
    let copy_port = crate::table_copy_port::live(db_runtime.clone(), runtime.handle().clone());
    let profile_port = crate::settings::ProfilePort(db_runtime.clone());
    let (runtime_tx, runtime_rx) = runtime.block_on(async { spawn_worker(db_runtime, 64) });
    let (bridge, command_rx, event_tx) = TaskBridge::with_channels();
    spawn_command_pump(command_rx, runtime_tx, runtime.handle().clone());
    spawn_event_pump(runtime_rx, event_tx, runtime.handle().clone());

    application().with_assets(assets::AllAssets).run(move |cx| {
        init(cx);
        super::theme::register_fonts(cx);
        crate::query_workbench::register_sql_editor_languages(cx);
        crate::query_workbench::register_table_cell_keys(cx);
        cx.set_global(copy_port);
        cx.set_global(profile_port);
        let mut runtime_settings = settings.clone();
        runtime_settings.ui_zoom = super::theme::resolve_ui_zoom(settings.ui_zoom);
        cx.set_global(preferences::AppSettings(runtime_settings.clone()));
        preferences::apply_theme(&runtime_settings, cx);
        preferences::apply_language(&runtime_settings);
        let session_path = super::session_restore::session_file_path(&data_dir);
        let pending_session = if capture_config.is_none() && settings.restore_tabs_on_startup {
            super::session_restore::load_session(&session_path)
        } else {
            None
        };
        let (width, height) = window_size(pending_session.as_ref());
        let is_capture = capture_config.is_some();
        if let Err(error) = open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(width), px(height)), cx)),
                window_min_size: Some(size(px(800.), px(560.))),
                // Draw our own title bar with window controls instead of the compositor's bar,
                // which otherwise stacks an empty OS title bar above the app header on Linux.
                window_decorations: cfg!(target_os = "linux").then_some(WindowDecorations::Client),
                ..TitleBar::window_options()
            },
            cx,
            move |window, cx| {
                if is_capture {
                    cx.activate(true);
                }
                if std::env::var("DB_PRO_GPUI_THEME").is_err()
                    && cx
                        .try_global::<preferences::AppSettings>()
                        .is_some_and(|s| s.0.theme.eq_ignore_ascii_case("system"))
                {
                    preferences::apply_theme_preference("system", Some(window), cx);
                }
                preferences::apply_ui_zoom(preferences::current_ui_zoom(cx), Some(window), cx);
                let window_handle = window.window_handle();
                cx.new(|cx| {
                    let mut shell = MigrationShell::new(bridge, runtime, window, cx);
                    shell.settings_store = Some(settings_store);
                    if let Some(config) = capture_config {
                        shell.capture = Some(capture::CaptureController::new(
                            config,
                            capture_sample_id,
                            window_handle,
                        ));
                    } else {
                        shell.default_connection_id = settings.default_connection_id.clone();
                        shell.session_sync = Some(super::session_restore::SessionSync::new(session_path));
                        shell.pending_session_restore = pending_session;
                        shell.report_last_crash(&data_dir);
                        if settings.check_for_updates {
                            shell.check_for_updates_on_startup(cx);
                        }
                    }
                    shell.saved_tasks.update(cx, |tasks, _| tasks.load(&data_dir));
                    shell.data_dir = Some(data_dir.clone());
                    shell.reschedule_saved_tasks(cx);
                    shell.start_idle_reaper(cx);
                    shell
                })
            },
        ) {
            tracing::error!(%error, "failed to open DB Pro GPUI window");
            cx.quit();
        }
    });
    Ok(())
}

fn import_legacy_layouts(runtime: &Runtime, db_runtime: &DbProRuntime) {
    match runtime.block_on(crate::legacy_diagram_layout::import(
        &db_runtime.schema_diagram_layout_api(),
    )) {
        Ok(0) => {}
        Ok(count) => tracing::info!(count, "imported legacy ER layout snapshots"),
        Err(error) => tracing::warn!(%error, "could not import legacy ER layouts"),
    }
}

fn prepare_capture_sample(
    runtime: &Runtime,
    db_runtime: &DbProRuntime,
    capture_config: Option<&capture::CaptureConfig>,
) -> Option<String> {
    let config = capture_config?;
    if !config.state.needs_sample_database() {
        return None;
    }
    match runtime.block_on(capture::ensure_capture_sample_db(db_runtime)) {
        Ok(id) => Some(id),
        Err(error) => {
            tracing::warn!(%error, "could not seed capture sample SQLite database");
            None
        }
    }
}

fn load_settings(
    runtime: &Runtime,
    settings_store: &preferences::SettingsStore,
) -> db_pro_core::domain::history::Settings {
    runtime
        .block_on(settings_store.repository.load())
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "could not load settings; using defaults");
            Default::default()
        })
}

fn init_tracing(data_dir: &std::path::Path) -> Option<db_pro_runtime::LoggingGuard> {
    let filter = std::env::var("RUST_LOG").unwrap_or_else(|_| "db_pro_runtime=info".to_owned());
    match db_pro_runtime::init_logging(data_dir, &filter) {
        Ok(guard) => Some(guard),
        Err(error) => {
            eprintln!(
                "warning: could not start file logging under {}: {error}",
                data_dir.display()
            );
            // Keep runtime logs visible on the console without the file layer.
            let _ = tracing_subscriber::fmt()
                .with_env_filter(tracing_subscriber::EnvFilter::new(&filter))
                .try_init();
            None
        }
    }
}

fn non_empty_env(key: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(key).filter(|value| !value.is_empty())
}

/// For binaries launched from `target/debug` or `target/release`, disable the OS keyring
/// unless the developer explicitly opted in. Packaged installs are unaffected.
fn configure_dev_secret_store() {
    use db_pro_runtime::{DISABLE_KEYRING_ENV, USE_KEYRING_ENV};

    if non_empty_env(USE_KEYRING_ENV).is_some() || non_empty_env(DISABLE_KEYRING_ENV).is_some() {
        return;
    }
    if !is_cargo_target_binary() {
        return;
    }
    std::env::set_var(DISABLE_KEYRING_ENV, "1");
    tracing::info!("cargo-target binary: OS keyring disabled (set {USE_KEYRING_ENV}=1 to enable Keychain prompts)");
}

fn is_cargo_target_binary() -> bool {
    std::env::current_exe()
        .ok()
        .as_ref()
        .and_then(|path| path.to_str())
        .is_some_and(|path| {
            path.contains("/target/debug/")
                || path.contains("/target/release/")
                || path.contains("\\target\\debug\\")
                || path.contains("\\target\\release\\")
        })
}

fn window_size(session: Option<&super::session_restore::WorkspaceSession>) -> (f32, f32) {
    if let Some(env_size) = std::env::var("DB_PRO_WINDOW_SIZE").ok().and_then(|raw| {
        let (width, height) = raw.split_once('x')?;
        let width = width.parse::<f32>().ok()?;
        let height = height.parse::<f32>().ok()?;
        (width.is_finite() && height.is_finite() && width >= 800.0 && height >= 560.0).then_some((width, height))
    }) {
        return env_size;
    }
    session
        .and_then(super::session_restore::WorkspaceSession::saved_window_size)
        .unwrap_or((1280.0, 800.0))
}
